#![cfg(not(target_os = "macos"))]

use async_executor::{
    executor::{JoinError, LocalSpawn, SpawnError},
    time::{self, Budget, Clock, TimeFuture, Timer},
};
use glommio::{LocalExecutorBuilder, Task};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
    time::Duration,
};

#[derive(Clone, Copy, Debug, Default)]
struct GlommioLocal;

struct GlommioJoin<T>(Task<T>);

impl<T: 'static> Future for GlommioJoin<T> {
    type Output = Result<T, JoinError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map(Ok)
    }
}

impl LocalSpawn for GlommioLocal {
    type LocalJoin<T>
        = GlommioJoin<T>
    where
        T: 'static;

    fn spawn_local<F>(&self, future: F) -> Result<Self::LocalJoin<F::Output>, SpawnError>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        Ok(GlommioJoin(glommio::spawn_local(future)))
    }

    fn spawn_local_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + 'static,
    {
        glommio::spawn_local(future).detach();
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct GlommioTimer;

impl Clock for GlommioTimer {}

impl Timer for GlommioTimer {
    fn sleep(&self, duration: Duration) -> TimeFuture<'_> {
        Box::pin(glommio::timer::sleep(duration))
    }
}

async fn run_example() -> Vec<String> {
    let spawner = GlommioLocal;
    let timer = GlommioTimer;
    let log = Rc::new(RefCell::new(vec!["glommio shard started".to_owned()]));
    let worker_done = Rc::new(Cell::new(false));

    let observer = spawner
        .spawn_local({
            let log = Rc::clone(&log);
            let worker_done = Rc::clone(&worker_done);
            async move {
                while !worker_done.get() {
                    timer.sleep(Duration::from_millis(1)).await;
                    glommio::yield_if_needed().await;
                }
                log.borrow_mut()
                    .push("observer: worker completion noticed".to_owned());
            }
        })
        .expect("local observer spawn should succeed");

    let worker = spawner
        .spawn_local({
            let log = Rc::clone(&log);
            let worker_done = Rc::clone(&worker_done);
            async move {
                let local_cache = Rc::new(RefCell::new(vec!["connection-42".to_owned()]));

                for step in ["decode request", "update local cache", "prepare reply"] {
                    timer.sleep(Duration::from_millis(5)).await;
                    glommio::yield_if_needed().await;
                    local_cache.borrow_mut().push(step.to_owned());
                    log.borrow_mut().push(format!("worker: {step}"));
                }

                worker_done.set(true);
                local_cache.borrow().len()
            }
        })
        .expect("local worker spawn should succeed");

    let cache_entries = worker.await.expect("worker should finish normally");
    observer.await.expect("observer should finish normally");

    let budget = Budget::after(&timer, Duration::from_millis(20));
    let follow_up = time::within_budget(&timer, budget, async {
        timer.sleep(Duration::from_millis(3)).await;
        log.borrow_mut().push(format!(
            "timer: follow-up after {cache_entries} local entries"
        ));
        log.borrow().len()
    })
    .await;

    match follow_up {
        Ok(entries) => log
            .borrow_mut()
            .push(format!("budget: completed with {entries} log entries")),
        Err(elapsed) => log
            .borrow_mut()
            .push(format!("budget: expired at {:?}", elapsed.deadline)),
    }

    log.borrow().clone()
}

pub(super) fn run() {
    let handle = LocalExecutorBuilder::default()
        .spawn(|| async move { run_example().await })
        .expect("glommio executor should start");

    let log = handle.join().expect("glommio executor should finish");
    for line in log {
        println!("{line}");
    }
}
