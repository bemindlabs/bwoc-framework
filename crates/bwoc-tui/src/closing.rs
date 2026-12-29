//! Ending a harness without losing what its session should remember.
//!
//! A `bwoc-harness --chat` answers `Quit` with `Bye` and only then saves the
//! conversation to deep memory (`deepMemoryCmd … mine`). Killing it right after
//! `Quit` ends it before that save. [`Closing`] is a harness that was told to
//! quit: one whose turn does not stop is ended, and one that is saving is left
//! to finish. The harness bounds the save itself, so a process left behind
//! always ends.

use std::io::{self, Write};
use std::process::{Child, ChildStdin};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use bwoc_core::chat_proto::{ChatEvent, ChatInput};

/// How long whatever is running has to stop before its harness is ended.
const TURN_LIMIT: Duration = Duration::from_secs(3);

/// How long quitting waits for a save before leaving it to the background.
pub(crate) const SAVE_WAIT: Duration = Duration::from_secs(10);

/// Ask the harness to stop what it is doing and quit. `turns` is how many
/// messages have no `TurnEnd` yet: each needs its own `Cancel`, because the
/// harness runs a message queued during a turn as the next turn, and would
/// otherwise finish them all before it reads `Quit`.
pub(crate) fn ask_to_quit(stdin: &mut ChildStdin, turns: usize) {
    let mut text = String::new();
    for input in std::iter::repeat_n(ChatInput::Cancel, turns).chain([ChatInput::Quit]) {
        if let Ok(line) = input.to_line() {
            text.push_str(&line);
            text.push('\n');
        }
    }
    // Best-effort: a broken pipe means the harness is already gone.
    let _ = stdin.write_all(text.as_bytes());
    let _ = stdin.flush();
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum State {
    /// No `Bye` yet: a turn, or a `/compact`, is still running.
    Stopping,
    /// `Bye` was sent: only the save is left.
    Saving,
    /// The harness ended by itself.
    Ended,
    /// It did not stop within [`TURN_LIMIT`], so it was ended.
    Killed,
}

/// A harness that was told to quit.
pub(crate) struct Closing {
    child: Child,
    rx: Receiver<ChatEvent>,
    said_bye: bool,
    since: Instant,
}

impl Closing {
    /// `said_bye`: the caller already took `Bye` off `rx`.
    pub(crate) fn new(child: Child, rx: Receiver<ChatEvent>, said_bye: bool) -> Self {
        Self {
            child,
            rx,
            said_bye,
            since: Instant::now(),
        }
    }

    pub(crate) fn poll(&mut self) -> State {
        self.read_events();
        // An error means the child cannot be waited for: nothing left to do.
        if !matches!(self.child.try_wait(), Ok(None)) {
            self.said_bye = true;
            return State::Ended;
        }
        if self.said_bye {
            return State::Saving;
        }
        if self.since.elapsed() < TURN_LIMIT {
            return State::Stopping;
        }
        self.kill();
        State::Killed
    }

    fn read_events(&mut self) {
        while !self.said_bye {
            match self.rx.try_recv() {
                Ok(ChatEvent::Bye) => self.said_bye = true,
                Ok(_) => {}
                // Its stdout closed: the harness is on its way out.
                Err(TryRecvError::Disconnected) => self.said_bye = true,
                Err(TryRecvError::Empty) => break,
            }
        }
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.said_bye = true;
    }
}

impl Drop for Closing {
    /// A harness that is saving goes on by itself. One whose turn still runs
    /// must not: nobody is left to see what it does.
    fn drop(&mut self) {
        self.read_events();
        if !self.said_bye {
            self.kill();
        }
    }
}

/// Drop the harnesses in `closing` that ended, and return how many had to be.
pub(crate) fn sweep(closing: &mut Vec<Closing>) -> usize {
    let mut killed = 0;
    closing.retain_mut(|c| match c.poll() {
        State::Ended => false,
        State::Killed => {
            killed += 1;
            false
        }
        State::Stopping | State::Saving => true,
    });
    killed
}

/// What [`wait`] left undone.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Left {
    /// Still saving, in the background.
    pub saving: usize,
    /// Ended during a turn, so not saved.
    pub killed: usize,
}

/// Wait up to `limit` for every harness in `closing` to end. `tick` paces the
/// loop, is told whether only saves are left, and returns `true` to stop
/// waiting now.
pub(crate) fn wait(
    mut closing: Vec<Closing>,
    limit: Duration,
    mut tick: impl FnMut(bool) -> io::Result<bool>,
) -> Left {
    let start = Instant::now();
    let mut left = Left::default();
    loop {
        left.killed += sweep(&mut closing);
        let stopping = closing.iter().filter(|c| !c.said_bye).count();
        // A terminal that is gone cannot show or answer anything: stop waiting.
        if closing.is_empty() || start.elapsed() >= limit || tick(stopping == 0).unwrap_or(true) {
            left.killed += stopping;
            left.saving = closing.len() - stopping;
            return left;
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::path::Path;
    use std::process::{Command, Stdio};

    const BYE: &str = r#"{"type":"bye"}"#;

    /// A stand-in harness: `script` is a `sh` script run in `dir`.
    fn harness(dir: &Path, script: &str) -> (Child, ChildStdin, Receiver<ChatEvent>) {
        let mut child = Command::new("sh")
            .args(["-c", script])
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if let Ok(ev) = serde_json::from_str(&line) {
                    let _ = tx.send(ev);
                }
            }
        });
        (child, stdin, rx)
    }

    /// Quit the way the TUI does, waiting at most `limit`.
    fn quit(dir: &Path, script: &str, turns: usize, limit: Duration) -> Left {
        let (child, mut stdin, rx) = harness(dir, script);
        ask_to_quit(&mut stdin, turns);
        wait(vec![Closing::new(child, rx, false)], limit, |_| {
            std::thread::sleep(Duration::from_millis(10));
            Ok(false)
        })
    }

    fn appears(path: &Path) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if path.exists() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn quitting_waits_for_the_save_after_bye() {
        let dir = tempfile::tempdir().unwrap();
        let script = format!("grep -q quit; echo '{BYE}'; sleep 0.3; touch saved");
        let left = quit(dir.path(), &script, 0, Duration::from_secs(20));
        assert_eq!(left, Left::default());
        assert!(dir.path().join("saved").exists());
    }

    #[test]
    fn a_slow_save_is_left_running_not_killed() {
        let dir = tempfile::tempdir().unwrap();
        let script = format!("grep -q quit; echo '{BYE}'; sleep 1; touch saved");
        let (child, mut stdin, rx) = harness(dir.path(), &script);
        ask_to_quit(&mut stdin, 0);
        let mut closing = Closing::new(child, rx, false);
        while closing.poll() == State::Stopping {
            std::thread::sleep(Duration::from_millis(5));
        }
        let left = wait(vec![closing], Duration::ZERO, |_| Ok(false));
        assert_eq!((left.saving, left.killed), (1, 0));
        assert!(!dir.path().join("saved").exists(), "it did not wait");
        assert!(appears(&dir.path().join("saved")));
    }

    #[test]
    fn a_second_ctrl_c_stops_the_wait() {
        let dir = tempfile::tempdir().unwrap();
        let (child, _stdin, rx) = harness(dir.path(), "exec sleep 30");
        let start = Instant::now();
        let left = wait(
            vec![Closing::new(child, rx, false)],
            Duration::from_secs(20),
            |_| Ok(true),
        );
        assert_eq!((left.saving, left.killed), (0, 1));
        assert!(start.elapsed() < TURN_LIMIT);
    }

    #[test]
    fn a_turn_that_does_not_stop_is_ended() {
        let dir = tempfile::tempdir().unwrap();
        // `exec`, so the process that is killed is the one that would write.
        let script = "exec sh -c 'sleep 5; touch ran-on'";
        let left = quit(dir.path(), script, 1, Duration::from_secs(20));
        assert_eq!((left.saving, left.killed), (0, 1));
        std::thread::sleep(Duration::from_secs(3));
        assert!(!dir.path().join("ran-on").exists());
    }

    #[test]
    fn every_open_turn_is_cancelled_before_quit() {
        let dir = tempfile::tempdir().unwrap();
        let script = format!("head -n 3 > got; echo '{BYE}'");
        quit(dir.path(), &script, 2, Duration::from_secs(20));
        let got = std::fs::read_to_string(dir.path().join("got")).unwrap();
        let inputs: Vec<_> = got.lines().map(ChatInput::from_line).collect();
        assert!(
            matches!(
                inputs[..],
                [
                    Ok(ChatInput::Cancel),
                    Ok(ChatInput::Cancel),
                    Ok(ChatInput::Quit)
                ]
            ),
            "{got}"
        );
    }

    #[test]
    fn a_harness_that_is_already_gone_needs_no_wait() {
        let dir = tempfile::tempdir().unwrap();
        let left = quit(dir.path(), "exit 0", 0, Duration::from_secs(20));
        assert_eq!(left, Left::default());
    }
}
