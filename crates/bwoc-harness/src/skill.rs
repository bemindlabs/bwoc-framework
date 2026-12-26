//! Runtime skills — PROTOTYPE.
//!
//! A framework skill whose `manifest.toml` has a `[runtime]` table becomes a
//! callable tool, `skill__<name>`. The parent reads the script once, at load,
//! and sends those bytes to the isolated turn-executor, so an edit on disk
//! during the session changes nothing. The child runs it without a shell, with
//! the arguments as JSON on stdin and no network. By default the script cannot
//! see the worktree either; `files = "worktree"` asks for it.
//!
//! ```toml
//! [runtime]
//! run    = ["python3", "-I"]   # interpreter; the script path is appended
//! script = "run.py"
//! input  = "input.schema.json"
//! files  = "none"              # or "worktree"
//! timeout_secs = 10
//! ```
//!
//! Nothing is discovered: a skill loads only when the operator names it with
//! `--skill <dir>`. There is no remembered trust decision yet.

use std::path::Path;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::HarnessError;
use crate::tools::{ToolContext, ToolImpl};

const MAX_SCRIPT_BYTES: usize = 256 * 1024;
const MAX_TIMEOUT_SECS: u64 = 120;

/// What of the worktree a skill may touch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileAccess {
    #[default]
    None,
    Worktree,
}

/// Everything the isolated child needs to run one skill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillExec {
    pub run: Vec<String>,
    pub script: String,
    pub files: FileAccess,
    pub timeout_secs: u64,
}

#[derive(Deserialize)]
struct Manifest {
    skill: Meta,
    runtime: Option<Runtime>,
}

#[derive(Deserialize)]
struct Meta {
    name: String,
    description: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Runtime {
    run: Vec<String>,
    script: String,
    input: String,
    #[serde(default)]
    files: FileAccess,
    #[serde(default = "default_timeout")]
    timeout_secs: u64,
}

fn default_timeout() -> u64 {
    30
}

/// A loaded runtime skill.
pub struct SkillTool {
    name: &'static str,
    description: &'static str,
    schema: Value,
    /// The schema file's exact bytes — part of the trust fingerprint.
    schema_bytes: Vec<u8>,
    exec: SkillExec,
}

impl SkillTool {
    /// Load the skill in `dir`, refusing one the operator has not trusted at
    /// this exact content. Any defect is an error: a skill the operator named
    /// must never be silently missing.
    pub fn load(dir: &Path) -> Result<Self, HarnessError> {
        let tool = Self::load_unchecked(dir)?;
        tool.verify_trust(dir)?;
        Ok(tool)
    }

    /// Load without the trust check. Only for tests and for the code path that
    /// has already checked (the loader is the only gate that matters).
    pub fn load_unchecked(dir: &Path) -> Result<Self, HarnessError> {
        let fail = |m: String| HarnessError::Other(format!("skill {}: {m}", dir.display()));
        let read = |name: &str| -> Result<String, HarnessError> {
            if Path::new(name).components().count() != 1
                || !crate::sandbox::is_confined(&dir.join(name), dir)
            {
                return Err(fail(format!(
                    "`{name}` must be a file in the skill directory"
                )));
            }
            std::fs::read_to_string(dir.join(name)).map_err(|e| fail(format!("{name}: {e}")))
        };
        let m: Manifest =
            toml::from_str(&read("manifest.toml")?).map_err(|e| fail(format!("manifest: {e}")))?;
        let rt = m
            .runtime
            .ok_or_else(|| fail("no [runtime] table — it is a document, not a tool".into()))?;
        let name_ok = !m.skill.name.is_empty()
            && m.skill.name.len() <= 48
            && m.skill
                .name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !name_ok {
            return Err(fail(format!("bad name `{}`", m.skill.name)));
        }
        if rt.run.is_empty() {
            return Err(fail("[runtime] run is empty".into()));
        }
        let script = read(&rt.script)?;
        if script.len() > MAX_SCRIPT_BYTES {
            return Err(fail(format!("script exceeds {MAX_SCRIPT_BYTES} bytes")));
        }
        let schema_body = read(&rt.input)?;
        let schema: Value =
            serde_json::from_str(&schema_body).map_err(|e| fail(format!("input: {e}")))?;
        Ok(Self {
            // Leaked for the `&'static str` ToolImpl API, as `McpTool` does.
            name: Box::leak(format!("skill__{}", m.skill.name).into_boxed_str()),
            description: Box::leak(m.skill.description.into_boxed_str()),
            schema,
            schema_bytes: schema_body.into_bytes(),
            exec: SkillExec {
                run: rt.run,
                script,
                files: rt.files,
                timeout_secs: rt.timeout_secs.clamp(1, MAX_TIMEOUT_SECS),
            },
        })
    }
}

impl SkillTool {
    /// Is this exact content trusted by the operator? A skill is trusted when
    /// `~/.bwoc/trusted-skills` holds `<sha256>  <dir>` for it, or when
    /// `BWOC_TRUST_SKILL=1` is set for this process.
    ///
    /// The hash covers what runs — the script, its argument schema, and the
    /// `[runtime]` values that change behaviour — not the prose beside them, so
    /// a SPEC typo never costs an approval and an edited script always does.
    fn verify_trust(&self, dir: &Path) -> Result<(), HarnessError> {
        use sha2::{Digest, Sha256};
        let canonical = bwoc_core::skill_trust::canonical_bytes(
            self.exec.script.as_bytes(),
            self.schema_bytes.as_slice(),
            &self.exec.run,
            match self.exec.files {
                FileAccess::None => "none",
                FileAccess::Worktree => "worktree",
            },
            self.exec.timeout_secs,
        );
        let hash = format!("{:x}", Sha256::digest(&canonical));
        if bwoc_core::skill_trust::is_trusted(dir, &hash) {
            return Ok(());
        }
        let list = bwoc_core::skill_trust::list_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "~/.bwoc/trusted-skills".to_string());
        let reason = match bwoc_core::skill_trust::list_path()
            .and_then(|l| bwoc_core::skill_trust::listed_hash_for(&l, dir))
        {
            Some(old) => format!(
                "approved for different content (hash {}…); the script, its schema or its [runtime] values changed",
                &old[..12.min(old.len())]
            ),
            None => "not trusted on this machine".to_string(),
        };
        Err(HarnessError::Other(format!(
            "skill {}: {reason}.\n  Trust it with:  bwoc skill trust {}\n  or add this line to {list}:\n  {}",
            dir.display(),
            dir.display(),
            bwoc_core::skill_trust::entry(&hash, dir)
        )))
    }
}

#[async_trait]
impl ToolImpl for SkillTool {
    fn name(&self) -> &'static str {
        self.name
    }
    fn description(&self) -> &'static str {
        self.description
    }
    fn parameters_schema(&self) -> Value {
        self.schema.clone()
    }
    fn skill_exec(&self) -> Option<&SkillExec> {
        Some(&self.exec)
    }
    /// Never runs in this process: the turn executor takes [`Self::skill_exec`]
    /// instead, and a platform without one gets this refusal.
    async fn execute(&self, _args: Value, _ctx: &ToolContext) -> Result<String, HarnessError> {
        Err(HarnessError::ToolExecution {
            tool: self.name.to_string(),
            reason: "runtime skills need the isolated turn-executor (unix only)".to_string(),
        })
    }
}

const EXITED: &str = "error: skill exited with ";
const FAILED: &str = "error: skill failed: ";

/// Why the skill failed, when `content` is the text [`run_in_child`] writes for
/// a failure. The isolated child answers in text only, so a caller that needs
/// an exit code has to read it back from here.
pub fn failure(content: &str) -> Option<&str> {
    let failed = content.starts_with(EXITED) || content.starts_with(FAILED);
    failed.then(|| content["error: ".len()..].trim_end())
}

/// Child side: run the skill. The process is already jailed; its cwd is the
/// per-turn tempdir.
#[cfg(unix)]
pub(crate) async fn run_in_child(skill: &SkillExec, args_json: &str, workdir: &Path) -> String {
    match try_run(skill, args_json, workdir).await {
        Ok(out) => out,
        Err(e) => format!("{FAILED}{e}"),
    }
}

#[cfg(unix)]
async fn try_run(skill: &SkillExec, args_json: &str, workdir: &Path) -> std::io::Result<String> {
    use std::process::Stdio;
    use tokio::io::AsyncWriteExt;

    let tmp = std::env::current_dir()?;
    let script = tmp.join("skill-script");
    std::fs::write(&script, &skill.script)?;
    let mut cmd = tokio::process::Command::new(&skill.run[0]);
    cmd.args(&skill.run[1..])
        .arg(&script)
        .current_dir(match skill.files {
            FileAccess::None => tmp.as_path(),
            FileAccess::Worktree => workdir,
        })
        .env_clear()
        .envs(crate::sandbox::scrub_env())
        // The operator's PATH may lead into $HOME, which the jail hides.
        .env("PATH", "/usr/local/bin:/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .process_group(0);
    let mut child = cmd.spawn()?;
    let pid = child.id();
    let mut stdin = child.stdin.take();
    let run = async {
        if let Some(mut pipe) = stdin.take() {
            // A script that exits without reading its input is not an error.
            let _ = pipe.write_all(args_json.as_bytes()).await;
        }
        child.wait_with_output().await
    };
    let limit = std::time::Duration::from_secs(skill.timeout_secs);
    let Ok(done) = tokio::time::timeout(limit, run).await else {
        crate::tools::impls::kill_process_group(pid);
        return Err(std::io::Error::other(format!(
            "timed out after {}s",
            skill.timeout_secs
        )));
    };
    let out = done?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if out.status.success() {
        return Ok(crate::tools::clamp_tool_output(stdout.into_owned()));
    }
    Ok(crate::tools::clamp_tool_output(format!(
        "{EXITED}{}: {}{}",
        out.status,
        stdout,
        String::from_utf8_lossy(&out.stderr)
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(manifest: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("manifest.toml"), manifest).unwrap();
        std::fs::write(d.path().join("run.py"), "print(1)").unwrap();
        std::fs::write(d.path().join("in.json"), "{\"type\":\"object\"}").unwrap();
        d
    }

    const HEAD: &str = "[skill]\nname = 'demo'\ndescription = 'd'\n";

    #[test]
    fn loads_with_no_file_access_by_default() {
        let d = skill(&format!(
            "{HEAD}[runtime]\nrun = ['python3']\nscript = 'run.py'\ninput = 'in.json'\n"
        ));
        let t = SkillTool::load_unchecked(d.path()).unwrap();
        assert_eq!(t.name(), "skill__demo");
        assert_eq!(t.skill_exec().unwrap().files, FileAccess::None);
    }

    #[test]
    fn load_refuses_an_untrusted_skill_and_says_how_to_trust_it() {
        // Skip when the operator widened trust for this process (CI does).
        if std::env::var_os(bwoc_core::skill_trust::ENV_TRUST_SKILL).is_some() {
            return;
        }
        let d = skill(&format!(
            "{HEAD}[runtime]\nrun = ['python3']\nscript = 'run.py'\ninput = 'in.json'\n"
        ));
        let err = match SkillTool::load(d.path()) {
            Ok(_) => panic!("an untrusted skill must not load"),
            Err(e) => e.to_string(),
        };
        assert!(err.contains("not trusted on this machine"), "{err}");
        assert!(err.contains("bwoc skill trust"), "{err}");
        // The line the operator has to add carries a 64-hex fingerprint and the
        // directory itself.
        assert!(err.contains(d.path().to_str().unwrap()), "{err}");
        assert!(
            err.split_whitespace()
                .any(|w| w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit())),
            "no fingerprint in: {err}"
        );
    }

    #[test]
    fn refuses_a_document_an_unknown_key_and_a_script_outside() {
        let load = |body: &str| {
            SkillTool::load_unchecked(skill(body).path())
                .err()
                .unwrap()
                .to_string()
        };
        assert!(load(HEAD).contains("no [runtime]"));
        let rt = "[runtime]\nrun = ['python3']\ninput = 'in.json'\n";
        assert!(
            load(&format!("{HEAD}{rt}script = 'run.py'\nnetwork = true\n")).contains("network")
        );
        assert!(load(&format!("{HEAD}{rt}script = '../run.py'\n")).contains("skill directory"));
        assert!(load(&format!("{HEAD}{rt}script = '/etc/passwd'\n")).contains("skill directory"));
    }
}
