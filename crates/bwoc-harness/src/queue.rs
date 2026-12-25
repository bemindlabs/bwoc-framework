//! Task queue — async, bounded, cancellable work queue.
//!
//! **P3 component** — Saṅgha + Padhāna 4 (the four right efforts applied to
//! managing and executing work items from the shared team task list).
//!
//! ## Responsibilities
//!
//! 1. **Task sourcing**: pulls claimable [`bwoc_core::team::Task`] items from
//!    an in-memory view of the team's `tasks.jsonl` (the file-lock and disk
//!    I/O are the CLI's responsibility; this module works with an injected
//!    [`TaskSource`] trait so tests can drive it with an in-memory mock).
//!
//! 2. **Bounded concurrency**: runs up to `capacity` workers in parallel (a
//!    `Semaphore` gates execution); back-pressure is applied to callers that
//!    try to enqueue beyond the limit. `capacity == 1` is one-at-a-time.
//!
//! 3. **One-in-flight per worktree**: a second enqueue for a task that
//!    maps to the same `worktree_path` is rejected with [`QueueError::Busy`].
//!
//! 4. **Cancellation**: a [`tokio_util::sync::CancellationToken`] shuts down
//!    the queue and all in-flight workers gracefully.
//!
//! 5. **Completion signalling**: on successful processing the queue calls
//!    [`complete_task`] via the injected [`TaskSource`] — this mirrors what
//!    the CLI `bwoc task complete` command does, keeping the two paths
//!    consistent.
//!
//! ## Dep-quarantine note
//!
//! `bwoc-core` is a lean crate (serde + serde_json + toml + thiserror only —
//! no tokio, no HTTP).  Adding it as a path dependency of `bwoc-harness` does
//! NOT break the dep-quarantine invariant; it only adds lean data-type code
//! to the harness, never heavy deps to bwoc-core.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use bwoc_core::team::{Task, TaskState};

use crate::error::HarnessError;
use crate::worker::{NoopRunner, SpawnRunner, WorkerConfig, WorkerSpec};

// ---------------------------------------------------------------------------
// TaskSource trait — injectable abstraction for Saṅgha integration
// ---------------------------------------------------------------------------

/// Provides the queue with access to the team's task list.
///
/// Production implementation reads/writes `tasks.jsonl` under a file lock
/// (managed at the CLI layer).  Tests inject [`InMemoryTaskSource`].
pub trait TaskSource: Send + Sync {
    /// Return all tasks currently visible to this agent.
    fn list_tasks(&self) -> Vec<Task>;

    /// Claim a task for `agent_id`.  Mutates the underlying store.
    fn claim(&self, task_id: &str, agent_id: &str) -> Result<(), HarnessError>;

    /// Mark a task as completed by `agent_id`.  Mutates the underlying store.
    fn complete(&self, task_id: &str, agent_id: &str) -> Result<(), HarnessError>;

    /// Roll back a claim: revert `task_id` from `InProgress` back to
    /// `Pending` when the queue rejected the item after it was already
    /// claimed.  This prevents tasks from being stranded as `in_progress`
    /// with no worker.
    ///
    /// Implementors that do not support unclaim (e.g. file-backed stores
    /// without write access) may return `Err(HarnessError::Other(...))`.
    fn unclaim(&self, task_id: &str, agent_id: &str) -> Result<(), HarnessError>;
}

// ---------------------------------------------------------------------------
// In-memory TaskSource for tests (and local task submissions)
// ---------------------------------------------------------------------------

/// An in-memory implementation of [`TaskSource`] for offline tests.
///
/// Thread-safe via a `Mutex<Vec<Task>>`.
pub struct InMemoryTaskSource {
    tasks: Mutex<Vec<Task>>,
}

impl InMemoryTaskSource {
    pub fn new(tasks: Vec<Task>) -> Self {
        Self {
            tasks: Mutex::new(tasks),
        }
    }

    /// Add a task directly (for test setup).
    pub fn push(&self, task: Task) {
        self.tasks.lock().unwrap().push(task);
    }
}

impl TaskSource for InMemoryTaskSource {
    fn list_tasks(&self) -> Vec<Task> {
        self.tasks.lock().unwrap().clone()
    }

    fn claim(&self, task_id: &str, agent_id: &str) -> Result<(), HarnessError> {
        let mut tasks = self.tasks.lock().unwrap();
        bwoc_core::team::claim_task(&mut tasks, task_id, agent_id)
            .map_err(|e| HarnessError::Other(e.to_string()))
    }

    fn complete(&self, task_id: &str, agent_id: &str) -> Result<(), HarnessError> {
        let mut tasks = self.tasks.lock().unwrap();
        bwoc_core::team::complete_task(&mut tasks, task_id, agent_id)
            .map_err(|e| HarnessError::Other(e.to_string()))
    }

    fn unclaim(&self, task_id: &str, agent_id: &str) -> Result<(), HarnessError> {
        let mut tasks = self.tasks.lock().unwrap();
        let task = tasks
            .iter_mut()
            .find(|t| t.id == task_id)
            .ok_or_else(|| HarnessError::Other(format!("unclaim: task `{task_id}` not found")))?;
        if task.state != TaskState::InProgress {
            return Err(HarnessError::Other(format!(
                "unclaim: task `{task_id}` is not in_progress (state: {:?})",
                task.state
            )));
        }
        if task.claimed_by.as_deref() != Some(agent_id) {
            return Err(HarnessError::Other(format!(
                "unclaim: task `{task_id}` is not claimed by `{agent_id}`"
            )));
        }
        task.state = TaskState::Pending;
        task.claimed_by = None;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Work item
// ---------------------------------------------------------------------------

/// A unit of work admitted to the queue.
#[derive(Debug)]
pub struct WorkItem {
    /// Task from the Saṅgha list (or a locally-submitted task).
    pub task: Task,
    /// The worktree the task runs in.  Used to enforce one-in-flight per
    /// worktree.
    pub worktree_path: PathBuf,
    /// One-shot channel to report the outcome back to the submitter.
    pub result_tx: oneshot::Sender<Result<(), HarnessError>>,
    /// How deep this task sits in a decomposed tree. The lead submits at 0; a
    /// task a worker hands back arrives at `depth + 1` (Phase 8, 3.24).
    pub depth: u8,
}

// ---------------------------------------------------------------------------
// Queue errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    #[error("queue is at capacity ({0} items in flight)")]
    AtCapacity(usize),
    #[error("worktree `{0}` already has a task in flight")]
    Busy(PathBuf),
    #[error("queue is shut down")]
    Shutdown,
    #[error("channel send error: {0}")]
    Send(String),
}

// ---------------------------------------------------------------------------
// TaskQueue — the bounded, cancellable work queue
// ---------------------------------------------------------------------------

/// A bounded, cancellable async task queue.
///
/// Clone-safe: the internal sender is an `Arc`-wrapped `mpsc::Sender` so
/// multiple callers can submit tasks concurrently.
#[derive(Clone)]
pub struct TaskQueue {
    sender: mpsc::Sender<WorkItem>,
    /// Tracks worktree paths that have an in-flight task.
    in_flight: Arc<Mutex<HashSet<PathBuf>>>,
    capacity: usize,
    cancel: CancellationToken,
}

// ---------------------------------------------------------------------------
// Worker runner wiring (HV2-1)
// ---------------------------------------------------------------------------

/// Bundles the [`SpawnRunner`] and [`WorkerConfig`] the worker loop uses to
/// turn a `WorkItem` into a running worker.  Held behind `Arc`s so the worker
/// task owns clones cheaply.
#[derive(Clone)]
struct RunnerCtx {
    runner: Arc<dyn SpawnRunner>,
    config: Arc<WorkerConfig>,
    /// A clone of the queue's sender: a worker that decomposed its task posts
    /// the children back here instead of running them in-process (its own turn
    /// is over by then, and the queue owns worktree creation).
    sender: mpsc::Sender<WorkItem>,
}

impl TaskQueue {
    /// Create a new queue and spawn the worker loop.
    ///
    /// `capacity` — maximum number of concurrent work items.  The underlying
    /// channel buffer is `capacity + 1` to allow one item to be queued while
    /// all slots are busy before back-pressure kicks in.
    ///
    /// The worker loop runs until `cancel` is cancelled or the sender is
    /// dropped.
    pub fn new(capacity: usize, cancel: CancellationToken) -> Self {
        // Default runner is a no-op (scheduling only) — preserves the queue's
        // historical behaviour for callers/tests that don't spawn real workers.
        Self::with_runner(
            capacity,
            cancel,
            Arc::new(NoopRunner),
            Arc::new(WorkerConfig::default()),
        )
    }

    /// Create a queue whose worker loop spawns real workers via `runner`.
    ///
    /// Each admitted `WorkItem` becomes a [`WorkerSpec`] (built from the item's
    /// task plus `config`) and is handed to `runner.run()`.
    pub fn with_runner(
        capacity: usize,
        cancel: CancellationToken,
        runner: Arc<dyn SpawnRunner>,
        config: Arc<WorkerConfig>,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<WorkItem>(capacity + 1);
        let in_flight: Arc<Mutex<HashSet<PathBuf>>> = Arc::new(Mutex::new(HashSet::new()));
        let in_flight_worker = Arc::clone(&in_flight);
        let cancel_worker = cancel.clone();
        let ctx = RunnerCtx {
            runner,
            config,
            sender: tx.clone(),
        };

        tokio::spawn(async move {
            run_worker(rx, in_flight_worker, cancel_worker, ctx, capacity.max(1)).await;
        });

        Self {
            sender: tx,
            in_flight,
            capacity,
            cancel,
        }
    }

    /// Submit a task to the queue.
    ///
    /// Returns `Err(QueueError::AtCapacity)` if the queue is full.
    /// Returns `Err(QueueError::Busy)` if the task's worktree already has a
    /// task in flight.
    /// Returns `Err(QueueError::Shutdown)` if the queue has been cancelled.
    pub async fn submit(&self, item: WorkItem) -> Result<(), QueueError> {
        if self.cancel.is_cancelled() {
            return Err(QueueError::Shutdown);
        }

        // Capacity + one-in-flight-per-worktree CHECK and the reservation
        // INSERT happen under a single lock acquisition — no TOCTOU window, so
        // two concurrent submits can't both pass the capacity gate.
        {
            let mut guard = self.in_flight.lock().unwrap();
            if guard.contains(&item.worktree_path) {
                return Err(QueueError::Busy(item.worktree_path.clone()));
            }
            if guard.len() >= self.capacity {
                return Err(QueueError::AtCapacity(self.capacity));
            }
            guard.insert(item.worktree_path.clone());
        }

        // If the send fails the worker loop will never see this item, so
        // release the slot we just reserved rather than leaking it.
        let worktree = item.worktree_path.clone();
        if let Err(e) = self.sender.send(item).await {
            self.in_flight.lock().unwrap().remove(&worktree);
            return Err(QueueError::Send(e.to_string()));
        }
        Ok(())
    }

    /// Cancel the queue — signals the worker loop to stop processing new items.
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}

// ---------------------------------------------------------------------------
// Worker loop
// ---------------------------------------------------------------------------

/// Post the tasks a finished worker handed back to the queue at `depth + 1`.
///
/// The contract is one JSON object per line in `<worktree>/.bwoc/subtasks.jsonl`:
/// `{"id": "kebab-case", "title": "..."}`. Each child gets its own worktree cut
/// from the same repository, and the same `WorkerConfig` — so it inherits the
/// lead's skills, model and budget. A malformed line is reported and skipped:
/// one bad line must not lose the rest of a decomposition.
async fn hand_back(item: &WorkItem, ctx: &RunnerCtx) {
    if ctx.config.max_depth == 0 || item.depth >= ctx.config.max_depth {
        return;
    }
    let (Some(repo_root), Some(worktree_base)) = (
        ctx.config.repo_root.as_ref(),
        ctx.config.worktree_base.as_ref(),
    ) else {
        return;
    };
    let path = item.worktree_path.join(".bwoc").join("subtasks.jsonl");
    let Ok(body) = fs::read_to_string(&path) else {
        return;
    };
    for (id, title) in parse_subtasks(&body) {
        let worktree = worktree_base.join(&id);
        if let Err(e) = crate::worker::git_worktree_add(repo_root, &worktree) {
            eprintln!("[bwoc-harness] subtasks: worktree add failed for `{id}`: {e}");
            continue;
        }
        let (result_tx, _rx) = oneshot::channel();
        let child = WorkItem {
            task: Task::new(id.clone(), title, Vec::new()),
            worktree_path: worktree,
            result_tx,
            depth: item.depth + 1,
        };
        if let Err(e) = ctx.sender.send(child).await {
            eprintln!("[bwoc-harness] subtasks: enqueue failed for `{id}`: {e}");
        }
    }
}

/// Read a subtask file body into `(id, title)` pairs. One JSON object per line.
///
/// A line that is not JSON, lacks `id`/`title`, or carries an id that could not
/// be a directory name is reported and dropped — the rest of the decomposition
/// still runs. The id is validated here because it becomes a worktree path.
fn parse_subtasks(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (n, line) in body.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                eprintln!(
                    "[bwoc-harness] subtasks: line {} is not JSON ({e}) — skipped",
                    n + 1
                );
                continue;
            }
        };
        let (Some(id), Some(title)) = (
            parsed.get("id").and_then(|v| v.as_str()),
            parsed.get("title").and_then(|v| v.as_str()),
        ) else {
            eprintln!(
                "[bwoc-harness] subtasks: line {} has no `id`/`title` — skipped",
                n + 1
            );
            continue;
        };
        if !is_task_id(id) {
            eprintln!("[bwoc-harness] subtasks: `{id}` is not a kebab-case id — skipped");
            continue;
        }
        out.push((id.to_string(), title.to_string()));
    }
    out
}

/// `kebab-case`, at most 64 characters — the same shape a task id has, because
/// it becomes a worktree directory name.
fn is_task_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The internal worker loop.  Receives `WorkItem`s and processes them, then
/// sends the outcome back via the item's `result_tx` channel.
///
/// Stops when `cancel` is signalled or all senders are dropped.
async fn run_worker(
    mut rx: mpsc::Receiver<WorkItem>,
    in_flight: Arc<Mutex<HashSet<PathBuf>>>,
    cancel: CancellationToken,
    ctx: RunnerCtx,
    capacity: usize,
) {
    // Up to `capacity` items execute at once: acquire a permit *before* taking
    // an item, so no more than `capacity` workers run concurrently, then spawn
    // the work so the accept loop is free to admit the next one. `capacity == 1`
    // reproduces the original one-at-a-time behaviour.
    let sem = Arc::new(Semaphore::new(capacity));
    // A `JoinSet` (not a `Vec<JoinHandle>`) so finished workers are reaped as we
    // go — a long-lived queue draining thousands of tasks must not accumulate
    // handles for its whole lifetime.
    let mut workers = tokio::task::JoinSet::new();

    'accept: loop {
        let permit = tokio::select! {
            biased;
            _ = cancel.cancelled() => break 'accept,
            // `acquire_owned` only errors on a closed semaphore, which we never do.
            p = sem.clone().acquire_owned() => p.expect("semaphore open"),
        };
        let item = tokio::select! {
            biased;
            _ = cancel.cancelled() => break 'accept,
            maybe = rx.recv() => match maybe {
                Some(it) => it,
                None => break 'accept, // all senders dropped
            },
        };

        let in_flight = Arc::clone(&in_flight);
        let cancel = cancel.clone();
        let ctx = ctx.clone();
        workers.spawn(async move {
            let worktree = item.worktree_path.clone();
            // Race the worker against cancellation so an in-flight worker is
            // interrupted, not merely stopped between items. `kill_on_drop` on
            // the subprocess runner reaps the child when its future is dropped.
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(HarnessError::Other("queue cancelled".to_string())),
                r = execute_item(&item, &ctx) => r,
            };
            in_flight.lock().unwrap().remove(&worktree);
            // A worker below the depth limit may hand work back (Phase 8, 3.24).
            // Do it before reporting, so the parent already has children queued.
            if let Ok(()) = &result {
                hand_back(&item, &ctx).await;
            }
            // Send outcome (ignore if the receiver has already dropped).
            let _ = item.result_tx.send(result);
            drop(permit); // free the slot only once the worker is fully done
        });
        // Reap any workers that have already finished so their handles don't
        // pile up across a long drain.
        while workers.try_join_next().is_some() {}
    }

    // Drain any items still buffered in the channel as cancelled.
    while let Ok(item) = rx.try_recv() {
        in_flight.lock().unwrap().remove(&item.worktree_path);
        let _ = item
            .result_tx
            .send(Err(HarnessError::Other("queue cancelled".to_string())));
    }
    // Let in-flight workers finish their own cancellation race (each already
    // sent its result + released its worktree slot).
    while workers.join_next().await.is_some() {}
}

/// Execute a [`WorkItem`] by spawning its worker (HV2-1).
///
/// The queue owns scheduling and cancellation; the actual work is delegated to
/// the injected [`SpawnRunner`].  A worker runs in its own worktree as a
/// separate `bwoc-harness` process, so the guardrails→permission→sandbox
/// invariant is re-applied by the child — this loop never executes task code
/// in-process.
async fn execute_item(item: &WorkItem, ctx: &RunnerCtx) -> Result<(), HarnessError> {
    // Verify the worktree exists before spawning into it.
    if !item.worktree_path.exists() {
        return Err(HarnessError::Other(format!(
            "worktree does not exist: {}",
            item.worktree_path.display()
        )));
    }
    let spec = WorkerSpec {
        task_id: item.task.id.clone(),
        prompt: item.task.title.clone(),
        worktree: item.worktree_path.clone(),
        model: ctx.config.model.clone(),
        endpoint: ctx.config.endpoint.clone(),
        skip_model_check: ctx.config.skip_model_check,
        token_budget: ctx.config.token_budget,
        cost_limit: ctx.config.cost_limit,
        cost_per_1m: ctx.config.cost_per_1m,
        vetted_mode: ctx.config.vetted_mode.clone(),
        skills: ctx.config.skills.clone(),
        depth: item.depth,
        max_depth: ctx.config.max_depth,
    };
    ctx.runner.run(&spec).await
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use bwoc_core::team::Task;
    use std::path::Path;
    use tempfile::TempDir;
    use tokio::sync::oneshot;

    // ── Helpers ──────────────────────────────────────────────────────────────

    fn pending_task(id: &str) -> Task {
        Task::new(id, format!("task {id}"), vec![])
    }

    fn make_queue(capacity: usize) -> (TaskQueue, CancellationToken) {
        let cancel = CancellationToken::new();
        let q = TaskQueue::new(capacity, cancel.clone());
        (q, cancel)
    }

    // ── Basic submit → result ────────────────────────────────────────────────

    #[tokio::test]
    async fn submit_task_receives_ok_result() {
        let tmp = TempDir::new().unwrap();
        let (queue, _cancel) = make_queue(4);

        let (tx, rx) = oneshot::channel();
        let item = WorkItem {
            task: pending_task("t1"),
            worktree_path: tmp.path().to_path_buf(),
            result_tx: tx,
            depth: 0,
        };

        queue.submit(item).await.unwrap();
        let result = rx.await.unwrap();
        assert!(result.is_ok(), "expected Ok, got {result:?}");
    }

    // ── Worktree busy guard ──────────────────────────────────────────────────

    #[tokio::test]
    async fn second_task_for_same_worktree_rejected_as_busy() {
        let tmp = TempDir::new().unwrap();
        let (queue, _cancel) = make_queue(4);

        let (tx1, _rx1) = oneshot::channel();
        let item1 = WorkItem {
            task: pending_task("t1"),
            worktree_path: tmp.path().to_path_buf(),
            result_tx: tx1,
            depth: 0,
        };
        queue.submit(item1).await.unwrap();

        // Second item for the same worktree must be rejected.
        let (tx2, _rx2) = oneshot::channel();
        let item2 = WorkItem {
            task: pending_task("t2"),
            worktree_path: tmp.path().to_path_buf(),
            result_tx: tx2,
            depth: 0,
        };
        let err = queue.submit(item2).await.unwrap_err();
        assert!(
            matches!(err, QueueError::Busy(_)),
            "expected Busy, got {err:?}"
        );
    }

    // ── Capacity limit ────────────────────────────────────────────────────────

    #[tokio::test]
    async fn queue_rejects_beyond_capacity() {
        let tmp = TempDir::new().unwrap();
        let (queue, _cancel) = make_queue(2);

        // Fill the queue with two distinct worktrees.
        let wt1 = tmp.path().join("wt1");
        std::fs::create_dir_all(&wt1).unwrap();
        let wt2 = tmp.path().join("wt2");
        std::fs::create_dir_all(&wt2).unwrap();
        let wt3 = tmp.path().join("wt3");
        std::fs::create_dir_all(&wt3).unwrap();

        let (tx1, _rx1) = oneshot::channel();
        queue
            .submit(WorkItem {
                task: pending_task("t1"),
                worktree_path: wt1,
                result_tx: tx1,
                depth: 0,
            })
            .await
            .unwrap();

        let (tx2, _rx2) = oneshot::channel();
        queue
            .submit(WorkItem {
                task: pending_task("t2"),
                worktree_path: wt2,
                result_tx: tx2,
                depth: 0,
            })
            .await
            .unwrap();

        // Third item must be rejected as AtCapacity (the two slots are
        // registered before the worker drains them).
        let (tx3, _rx3) = oneshot::channel();
        let err = queue
            .submit(WorkItem {
                task: pending_task("t3"),
                worktree_path: wt3,
                result_tx: tx3,
                depth: 0,
            })
            .await
            .unwrap_err();

        assert!(
            matches!(err, QueueError::AtCapacity(_)),
            "expected AtCapacity, got {err:?}"
        );
    }

    // ── Cancellation ──────────────────────────────────────────────────────────

    #[tokio::test]
    async fn cancelled_queue_rejects_new_submissions() {
        let tmp = TempDir::new().unwrap();
        let (queue, cancel) = make_queue(4);
        cancel.cancel();

        // Brief yield to let the worker loop process the cancel signal.
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let (tx, _rx) = oneshot::channel();
        let err = queue
            .submit(WorkItem {
                task: pending_task("t1"),
                worktree_path: tmp.path().to_path_buf(),
                result_tx: tx,
                depth: 0,
            })
            .await
            .unwrap_err();

        assert!(
            matches!(err, QueueError::Shutdown),
            "expected Shutdown, got {err:?}"
        );
    }

    // ── InMemoryTaskSource claim/complete ────────────────────────────────────

    #[test]
    fn in_memory_source_claim_and_complete() {
        let source = InMemoryTaskSource::new(vec![pending_task("t1")]);
        source.claim("t1", "agent-oracle").unwrap();
        let tasks = source.list_tasks();
        assert_eq!(tasks[0].state, TaskState::InProgress);
        assert_eq!(tasks[0].claimed_by.as_deref(), Some("agent-oracle"));

        source.complete("t1", "agent-oracle").unwrap();
        let tasks = source.list_tasks();
        assert_eq!(tasks[0].state, TaskState::Completed);
    }

    #[test]
    fn in_memory_source_claim_twice_fails() {
        let source = InMemoryTaskSource::new(vec![pending_task("t1")]);
        source.claim("t1", "agent-oracle").unwrap();
        // Second claim for the same task must fail.
        let err = source.claim("t1", "agent-pi").unwrap_err();
        assert!(
            matches!(err, HarnessError::Other(_)),
            "expected Other error, got {err:?}"
        );
    }

    #[test]
    fn unclaim_reverts_task_to_pending() {
        let source = InMemoryTaskSource::new(vec![pending_task("t1")]);
        // Claim it first.
        source.claim("t1", "agent-oracle").unwrap();
        let tasks = source.list_tasks();
        assert_eq!(tasks[0].state, TaskState::InProgress);

        // Unclaim should revert to Pending.
        source.unclaim("t1", "agent-oracle").unwrap();
        let tasks = source.list_tasks();
        assert_eq!(tasks[0].state, TaskState::Pending);
        assert!(tasks[0].claimed_by.is_none());
    }

    #[test]
    fn unclaim_wrong_agent_fails() {
        let source = InMemoryTaskSource::new(vec![pending_task("t1")]);
        source.claim("t1", "agent-oracle").unwrap();
        let err = source.unclaim("t1", "agent-pi").unwrap_err();
        assert!(matches!(err, HarnessError::Other(_)));
    }

    // ── Runner integration (HV2-1) ────────────────────────────────────────────

    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A SpawnRunner that records how many times it ran and returns a fixed
    /// outcome — proves the queue routes WorkItems to the injected runner.
    struct CountingRunner {
        calls: Arc<AtomicUsize>,
        ok: bool,
    }

    #[async_trait::async_trait]
    impl SpawnRunner for CountingRunner {
        async fn run(&self, spec: &WorkerSpec) -> Result<(), HarnessError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.ok {
                Ok(())
            } else {
                Err(HarnessError::Other(format!(
                    "worker {} failed",
                    spec.task_id
                )))
            }
        }
    }

    #[tokio::test]
    async fn with_runner_routes_item_to_runner_and_returns_ok() {
        let tmp = TempDir::new().unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let cancel = CancellationToken::new();
        let queue = TaskQueue::with_runner(
            4,
            cancel,
            Arc::new(CountingRunner {
                calls: Arc::clone(&calls),
                ok: true,
            }),
            Arc::new(WorkerConfig::default()),
        );

        let (tx, rx) = oneshot::channel();
        queue
            .submit(WorkItem {
                task: pending_task("t1"),
                worktree_path: tmp.path().to_path_buf(),
                result_tx: tx,
                depth: 0,
            })
            .await
            .unwrap();

        assert!(rx.await.unwrap().is_ok());
        assert_eq!(calls.load(Ordering::SeqCst), 1, "runner ran exactly once");
    }

    #[tokio::test]
    async fn with_runner_propagates_worker_failure() {
        let tmp = TempDir::new().unwrap();
        let cancel = CancellationToken::new();
        let queue = TaskQueue::with_runner(
            4,
            cancel,
            Arc::new(CountingRunner {
                calls: Arc::new(AtomicUsize::new(0)),
                ok: false,
            }),
            Arc::new(WorkerConfig::default()),
        );

        let (tx, rx) = oneshot::channel();
        queue
            .submit(WorkItem {
                task: pending_task("t1"),
                worktree_path: tmp.path().to_path_buf(),
                result_tx: tx,
                depth: 0,
            })
            .await
            .unwrap();

        assert!(rx.await.unwrap().is_err(), "worker failure propagates");
    }

    /// A runner that decomposes the root task: on a task at depth 0 it writes
    /// one child line into its worktree, exactly as a worker would.
    struct SplitsRunner {
        calls: Arc<AtomicUsize>,
        seen_depths: Arc<Mutex<Vec<u8>>>,
    }

    #[async_trait::async_trait]
    impl SpawnRunner for SplitsRunner {
        async fn run(&self, spec: &WorkerSpec) -> Result<(), HarnessError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen_depths.lock().unwrap().push(spec.depth);
            if spec.depth == 0 {
                let dir = spec.worktree.join(".bwoc");
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(
                    dir.join("subtasks.jsonl"),
                    "{\"id\":\"child-1\",\"title\":\"do the smaller thing\"}\n",
                )
                .unwrap();
            }
            Ok(())
        }
    }

    fn init_repo(repo: &Path) {
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(repo)
                .args(args)
                .output()
                .expect("git runs");
            assert!(
                out.status.success(),
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "test@example.com"]);
        git(&["config", "user.name", "test"]);
        std::fs::write(repo.join("README.md"), "seed\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "seed"]);
    }

    /// 3.24 end to end: a worker below `max_depth` writes a subtask file; the
    /// queue must cut a worktree for it and run it as its own task.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_below_the_depth_limit_hands_work_back() {
        let repo = TempDir::new().unwrap();
        init_repo(repo.path());
        let base = repo.path().join(".bwoc").join("worktrees");
        let root_worktree = base.join("root");
        crate::worker::git_worktree_add(repo.path(), &root_worktree).unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let depths = Arc::new(Mutex::new(Vec::new()));
        let cancel = CancellationToken::new();
        let config = WorkerConfig {
            repo_root: Some(repo.path().to_path_buf()),
            worktree_base: Some(base.clone()),
            max_depth: 1,
            ..WorkerConfig::default()
        };
        let queue = TaskQueue::with_runner(
            1,
            cancel.clone(),
            Arc::new(SplitsRunner {
                calls: Arc::clone(&calls),
                seen_depths: Arc::clone(&depths),
            }),
            Arc::new(config),
        );

        let (tx, rx) = oneshot::channel();
        queue
            .submit(WorkItem {
                task: pending_task("root"),
                worktree_path: root_worktree,
                result_tx: tx,
                depth: 0,
            })
            .await
            .unwrap();
        assert!(rx.await.unwrap().is_ok(), "root task completes");

        // The child is posted back through the queue; give the loop a moment.
        let child_worktree = base.join("child-1");
        for _ in 0..100 {
            if depths.lock().unwrap().last().copied().unwrap_or(0) == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        cancel.cancel();
        assert!(child_worktree.exists(), "a worktree was cut for the child");
        assert_eq!(
            depths.lock().unwrap().as_slice(),
            &[0, 1],
            "root ran at depth 0, the handed-back task at depth 1"
        );
    }

    /// The bound holds: at `max_depth` a worker is not told to decompose, and a
    /// subtask file it writes anyway is not drained.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_worker_at_the_limit_hands_nothing_back() {
        let repo = TempDir::new().unwrap();
        init_repo(repo.path());
        let base = repo.path().join(".bwoc").join("worktrees");
        let root_worktree = base.join("root");
        crate::worker::git_worktree_add(repo.path(), &root_worktree).unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let depths = Arc::new(Mutex::new(Vec::new()));
        let cancel = CancellationToken::new();
        let config = WorkerConfig {
            repo_root: Some(repo.path().to_path_buf()),
            worktree_base: Some(base.clone()),
            max_depth: 0,
            ..WorkerConfig::default()
        };
        let queue = TaskQueue::with_runner(
            1,
            cancel.clone(),
            Arc::new(SplitsRunner {
                calls: Arc::clone(&calls),
                seen_depths: Arc::clone(&depths),
            }),
            Arc::new(config),
        );
        let (tx, rx) = oneshot::channel();
        queue
            .submit(WorkItem {
                task: pending_task("root"),
                worktree_path: root_worktree,
                result_tx: tx,
                depth: 0,
            })
            .await
            .unwrap();
        assert!(rx.await.unwrap().is_ok());
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        cancel.cancel();
        assert_eq!(depths.lock().unwrap().as_slice(), &[0], "no child ran");
    }

    #[test]
    fn parse_subtasks_keeps_valid_lines_and_drops_the_rest() {
        let body = "{\"id\":\"split-a\",\"title\":\"first half\"}\n\
                    \n\
                    {\"id\":\"split-b\"}\n\
                    not json\n\
                    {\"id\":\"Bad/Path\",\"title\":\"escape\"}\n\
                    {\"id\":\"split-c\",\"title\":\"third\"}\n";
        let got = parse_subtasks(body);
        assert_eq!(
            got,
            vec![
                ("split-a".to_string(), "first half".to_string()),
                ("split-c".to_string(), "third".to_string()),
            ],
            "valid lines survive, malformed ones are dropped"
        );
    }

    #[test]
    fn task_ids_are_kebab_case_and_bounded() {
        for ok in ["a", "split-a", "t1", "long-but-fine-id"] {
            assert!(is_task_id(ok), "{ok} should be accepted");
        }
        for bad in [
            "",
            "-lead",
            "trail-",
            "Upper",
            "with space",
            "a/b",
            "..",
            &"x".repeat(65),
        ] {
            assert!(!is_task_id(bad), "{bad:?} must be rejected");
        }
    }
}
