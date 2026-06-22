use std::{future::Future, pin::Pin};

/// Boxed error type used by portable executor traits.
pub type BoxError = Box<dyn std::error::Error + Send + Sync + 'static>;
/// Boxed `Send` future used by adapters that erase concrete future types.
pub type BoxSendFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;
/// Boxed local future used by adapters for thread-affine tasks.
pub type BoxLocalFuture<T> = Pin<Box<dyn Future<Output = T> + 'static>>;

/// Portable task-spawn failures.
#[derive(Debug)]
#[non_exhaustive]
pub enum SpawnError {
    /// The runtime is shutting down and cannot accept more work.
    Shutdown,
    /// Local spawning was requested outside the required runtime context.
    NoLocalContext,
    /// The runtime rejected the task because it is at capacity.
    AtCapacity,
    /// The backend does not support the requested capability.
    Unsupported(&'static str),
    /// Backend-specific failure.
    Other(BoxError),
}

/// Portable failures that can occur while awaiting a spawned task.
#[derive(Debug)]
#[non_exhaustive]
pub enum JoinError {
    /// The task was cancelled before it completed.
    Cancelled,
    /// The task panicked while running.
    Panicked,
    /// The runtime shut down before completion could be observed.
    Shutdown,
    /// The backend does not support reporting this join condition.
    Unsupported(&'static str),
    /// Backend-specific failure.
    Other(BoxError),
}

/// A spawned task that can be awaited for completion.
///
/// The output is normalized to `Result<T, JoinError>` so adapters can wrap
/// runtimes that return task values directly as well as runtimes that surface
/// join failures explicitly.
pub trait TaskHandle<T>: Future<Output = Result<T, JoinError>> + 'static {}

impl<T, H> TaskHandle<T> for H where H: Future<Output = Result<T, JoinError>> + 'static {}

/// Best-effort task cancellation.
///
/// Backends differ on whether cancellation is guaranteed, cooperative, or only
/// effective before a task starts running.
pub trait AbortableHandle {
    /// Requests cancellation of the task.
    fn abort(&self);
}

/// Portable spawning for the subset of tasks that are `Send`.
///
/// This is the shared layer callers can use when they do not care whether the
/// backing runtime is otherwise local-first or multi-threaded.
pub trait SpawnSend: 'static {
    /// Join handle returned for spawned `Send` tasks.
    type Join<T>: TaskHandle<T> + Send + 'static
    where
        T: Send + 'static;

    /// Spawns a `Send` task and returns a join handle for its output.
    fn spawn<F>(&self, future: F) -> Result<Self::Join<F::Output>, SpawnError>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static;

    /// Spawns a `Send` task and discards its result.
    fn spawn_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + Send + 'static;
}

/// Conventional executor spawning for `Send` tasks.
///
/// `Spawn` is kept as a semantic alias over [`SpawnSend`], while
/// locality-sensitive runtimes can additionally implement [`LocalSpawn`] for
/// `!Send` tasks.
pub trait Spawn: SpawnSend {}

impl<T> Spawn for T where T: SpawnSend + ?Sized {}

/// Thread-affine spawning for local `!Send` tasks.
pub trait LocalSpawn: 'static {
    /// Join handle returned for spawned local tasks.
    type LocalJoin<T>: TaskHandle<T> + 'static
    where
        T: 'static;

    /// Spawns a thread-affine task and returns a join handle for its output.
    fn spawn_local<F>(&self, future: F) -> Result<Self::LocalJoin<F::Output>, SpawnError>
    where
        F: Future + 'static,
        F::Output: 'static;

    /// Spawns a thread-affine task and discards its result.
    fn spawn_local_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + 'static;
}

/// Blocking work execution for runtimes that expose a worker pool.
pub trait SpawnBlocking: 'static {
    /// Join handle returned for blocking work items.
    type BlockingJoin<T>: TaskHandle<T> + Send + 'static
    where
        T: Send + 'static;

    /// Runs a blocking closure on the runtime's worker pool.
    fn spawn_blocking<F, T>(&self, f: F) -> Result<Self::BlockingJoin<T>, SpawnError>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static;
}
