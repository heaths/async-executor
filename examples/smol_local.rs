use async_executor::{
    executor::{JoinError, LocalSpawn, SpawnError},
    time::{self, Clock, Elapsed, TimeFuture, Timer},
};
use smol::LocalExecutor;
use std::{
    cell::RefCell,
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
    time::Duration,
};

struct SmolLocalRuntime {
    executor: &'static LocalExecutor<'static>,
}

impl SmolLocalRuntime {
    fn new() -> Self {
        Self {
            executor: Box::leak(Box::new(LocalExecutor::new())),
        }
    }

    fn run<F>(&self, future: F) -> F::Output
    where
        F: Future,
    {
        smol::block_on(self.executor.run(future))
    }
}

struct SmolJoin<T>(smol::Task<T>);

impl<T> Future for SmolJoin<T> {
    type Output = Result<T, JoinError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map(Ok)
    }
}

impl LocalSpawn for SmolLocalRuntime {
    type LocalJoin<T>
        = SmolJoin<T>
    where
        T: 'static;

    fn spawn_local<F>(&self, future: F) -> Result<Self::LocalJoin<F::Output>, SpawnError>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        Ok(SmolJoin(self.executor.spawn(future)))
    }

    fn spawn_local_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + 'static,
    {
        self.executor.spawn(future).detach();
        Ok(())
    }
}

impl Clock for SmolLocalRuntime {}

impl Timer for SmolLocalRuntime {
    fn sleep(&self, duration: Duration) -> TimeFuture<'_> {
        Box::pin(async move {
            smol::Timer::after(duration).await;
        })
    }
}

async fn load_preview<R>(runtime: &R, cache: Rc<RefCell<Vec<String>>>) -> Result<String, String>
where
    R: LocalSpawn + Timer,
{
    let task = runtime
        .spawn_local({
            let cache = Rc::clone(&cache);

            async move {
                smol::Timer::after(Duration::from_millis(20)).await;

                let note = format!("preview #{}", cache.borrow().len() + 1);
                cache.borrow_mut().push(note.clone());
                note
            }
        })
        .map_err(format_spawn)?;

    let note = time::timeout(runtime, Duration::from_millis(200), task)
        .await
        .map_err(format_elapsed)?
        .map_err(format_join)?;

    Ok(note)
}

fn format_spawn(error: SpawnError) -> String {
    format!("spawn failed: {error:?}")
}

fn format_join(error: JoinError) -> String {
    format!("join failed: {error:?}")
}

fn format_elapsed(error: Elapsed) -> String {
    format!(
        "timed out waiting for local task until {:?}",
        error.deadline
    )
}

fn main() {
    let runtime = SmolLocalRuntime::new();
    let cache = Rc::new(RefCell::new(vec!["booted local state".to_owned()]));

    match runtime.run(load_preview(&runtime, Rc::clone(&cache))) {
        Ok(note) => {
            println!("{note}");
            println!("cache = {:?}", cache.borrow().as_slice());
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
