use async_executor::{
    executor::{JoinError, LocalSpawn, SpawnError},
    time::{Clock, TimeFuture, Timer, timeout},
};
use std::{cell::RefCell, collections::VecDeque, future::Future, pin::Pin, rc::Rc, time::Duration};

#[derive(Clone, Copy, Debug, Default)]
struct MonoioLocal;

impl Clock for MonoioLocal {}

impl Timer for MonoioLocal {
    fn sleep(&self, duration: Duration) -> TimeFuture<'_> {
        Box::pin(async move {
            monoio::time::sleep(duration).await;
        })
    }
}

impl LocalSpawn for MonoioLocal {
    type LocalJoin<T>
        = Pin<Box<dyn Future<Output = Result<T, JoinError>> + 'static>>
    where
        T: 'static;

    fn spawn_local<F>(&self, future: F) -> Result<Self::LocalJoin<F::Output>, SpawnError>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        let handle = monoio::spawn(future);
        Ok(Box::pin(async move { Ok(handle.await) }))
    }

    fn spawn_local_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + 'static,
    {
        monoio::spawn(future);
        Ok(())
    }
}

async fn echo_once<R>(runtime: R) -> String
where
    R: LocalSpawn + Timer + Clone + 'static,
{
    let inbox = Rc::new(RefCell::new(VecDeque::from([String::from("ping")])));
    let transcript = Rc::new(RefCell::new(Vec::<String>::new()));

    let echo_task = {
        let inbox = Rc::clone(&inbox);
        let transcript = Rc::clone(&transcript);
        let spawner = runtime.clone();
        let timer = runtime.clone();

        spawner
            .spawn_local(async move {
                let message = inbox
                    .borrow_mut()
                    .pop_front()
                    .expect("a local request should be queued");
                transcript.borrow_mut().push(format!("recv:{message}"));
                timer.sleep(Duration::from_millis(10)).await;

                let reply = format!("echo:{message}");
                transcript.borrow_mut().push(format!("send:{reply}"));
                reply
            })
            .expect("monoio local spawn should succeed")
    };

    let echoed = timeout(&runtime, Duration::from_millis(50), echo_task)
        .await
        .expect("local echo should finish before the timeout")
        .expect("monoio local join is infallible in this adapter");

    assert_eq!(echoed, "echo:ping");
    assert_eq!(
        transcript.borrow().as_slice(),
        ["recv:ping", "send:echo:ping"]
    );
    echoed
}

async fn timeout_demo<R>(runtime: R)
where
    R: LocalSpawn + Timer + Clone + 'static,
{
    let shared = Rc::new(RefCell::new(0usize));
    let slow_task = {
        let shared = Rc::clone(&shared);
        let spawner = runtime.clone();
        let timer = runtime.clone();

        spawner
            .spawn_local(async move {
                timer.sleep(Duration::from_millis(25)).await;
                *shared.borrow_mut() += 1;
            })
            .expect("monoio local spawn should succeed")
    };

    assert!(
        timeout(&runtime, Duration::from_millis(5), slow_task)
            .await
            .is_err(),
        "the timeout helper should work with a local-only runtime",
    );

    runtime.sleep(Duration::from_millis(40)).await;
    assert_eq!(
        *shared.borrow(),
        1,
        "dropping the join handle should not cancel monoio background work",
    );
}

#[monoio::main(timer_enabled = true)]
async fn main() {
    let runtime = MonoioLocal;
    let echoed = echo_once(runtime).await;
    timeout_demo(runtime).await;
    println!("monoio local echo completed with {echoed}");
}
