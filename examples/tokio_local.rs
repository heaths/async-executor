use async_executor::{
    executor::{AbortableHandle, JoinError, LocalSpawn, SpawnError, SpawnSend},
    fs::{File as _, FileSystem as _, FileType, Metadata, OpenOptions},
    time::{Timer as _, timeout},
};
use std::{
    cell::RefCell,
    future::Future,
    io,
    path::{Path, PathBuf},
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
    time::{Duration, SystemTime},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::task::LocalSet;

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

#[derive(Clone, Copy, Debug, Default)]
struct TokioExecutor;

#[derive(Clone, Copy, Debug, Default)]
struct TokioLocalExecutor;

#[derive(Clone, Copy, Debug, Default)]
struct TokioTimer;

#[derive(Clone, Copy, Debug, Default)]
struct TokioFs;

struct TokioFile(tokio::fs::File);

struct TokioJoin<T>(tokio::task::JoinHandle<T>);

impl<T> Future for TokioJoin<T> {
    type Output = Result<T, JoinError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.get_mut().0).poll(cx) {
            Poll::Ready(Ok(output)) => Poll::Ready(Ok(output)),
            Poll::Ready(Err(error)) if error.is_cancelled() => {
                Poll::Ready(Err(JoinError::Cancelled))
            }
            Poll::Ready(Err(error)) if error.is_panic() => Poll::Ready(Err(JoinError::Panicked)),
            Poll::Ready(Err(error)) => Poll::Ready(Err(JoinError::Other(Box::new(error)))),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<T> AbortableHandle for TokioJoin<T> {
    fn abort(&self) {
        self.0.abort();
    }
}

impl SpawnSend for TokioExecutor {
    type Join<T>
        = TokioJoin<T>
    where
        T: Send + 'static;

    fn spawn<F>(&self, future: F) -> Result<Self::Join<F::Output>, SpawnError>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let handle = tokio::runtime::Handle::try_current()
            .map_err(|_| SpawnError::Unsupported("tokio runtime not available"))?;
        Ok(TokioJoin(handle.spawn(future)))
    }

    fn spawn_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let handle = tokio::runtime::Handle::try_current()
            .map_err(|_| SpawnError::Unsupported("tokio runtime not available"))?;
        handle.spawn(future);
        Ok(())
    }
}

impl LocalSpawn for TokioLocalExecutor {
    type LocalJoin<T>
        = TokioJoin<T>
    where
        T: 'static;

    fn spawn_local<F>(&self, future: F) -> Result<Self::LocalJoin<F::Output>, SpawnError>
    where
        F: Future + 'static,
        F::Output: 'static,
    {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            TokioJoin(tokio::task::spawn_local(future))
        }))
        .map_err(|_| SpawnError::NoLocalContext)
    }

    fn spawn_local_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + 'static,
    {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            tokio::task::spawn_local(future)
        }))
        .map(|_| ())
        .map_err(|_| SpawnError::NoLocalContext)
    }
}

impl async_executor::time::Clock for TokioTimer {}

impl async_executor::time::Timer for TokioTimer {
    fn sleep(&self, duration: Duration) -> async_executor::time::TimeFuture<'_> {
        Box::pin(tokio::time::sleep(duration))
    }
}

impl async_executor::fs::FileSystem for TokioFs {
    type File = TokioFile;
    type Open<'a> = BoxFuture<'a, io::Result<Self::File>>;
    type Read<'a> = BoxFuture<'a, io::Result<Vec<u8>>>;
    type Write<'a> = BoxFuture<'a, io::Result<()>>;
    type CreateDirAll<'a> = BoxFuture<'a, io::Result<()>>;
    type RemoveFile<'a> = BoxFuture<'a, io::Result<()>>;
    type Metadata<'a> = BoxFuture<'a, io::Result<Metadata>>;

    fn open(&self, path: &Path, options: OpenOptions) -> Self::Open<'_> {
        let path = path.to_path_buf();
        Box::pin(async move {
            let mut open = tokio::fs::OpenOptions::new();
            open.read(options.read)
                .write(options.write)
                .create(options.create)
                .create_new(options.create_new)
                .truncate(options.truncate)
                .append(options.append);
            open.open(path).await.map(TokioFile)
        })
    }

    fn read(&self, path: &Path) -> Self::Read<'_> {
        let path = path.to_path_buf();
        Box::pin(tokio::fs::read(path))
    }

    fn write(&self, path: &Path, contents: Vec<u8>) -> Self::Write<'_> {
        let path = path.to_path_buf();
        Box::pin(async move { tokio::fs::write(path, contents).await })
    }

    fn create_dir_all(&self, path: &Path) -> Self::CreateDirAll<'_> {
        let path = path.to_path_buf();
        Box::pin(async move { tokio::fs::create_dir_all(path).await })
    }

    fn remove_file(&self, path: &Path) -> Self::RemoveFile<'_> {
        let path = path.to_path_buf();
        Box::pin(async move { tokio::fs::remove_file(path).await })
    }

    fn metadata(&self, path: &Path) -> Self::Metadata<'_> {
        let path = path.to_path_buf();
        Box::pin(async move {
            let metadata = tokio::fs::metadata(path).await?;
            Ok(Metadata {
                file_type: file_type(&metadata),
                len: metadata.len(),
                modified: metadata.modified().ok(),
            })
        })
    }
}

impl async_executor::fs::File for TokioFile {
    type Read<'a> = BoxFuture<'a, io::Result<(Vec<u8>, usize)>>;
    type WriteAll<'a> = BoxFuture<'a, io::Result<Vec<u8>>>;
    type Flush<'a> = BoxFuture<'a, io::Result<()>>;
    type SyncAll<'a> = BoxFuture<'a, io::Result<()>>;

    fn read(&mut self, buf: Vec<u8>) -> Self::Read<'_> {
        let file = &mut self.0;
        Box::pin(async move {
            let mut buf = buf;
            let read = file.read(&mut buf).await?;
            Ok((buf, read))
        })
    }

    fn write_all(&mut self, buf: Vec<u8>) -> Self::WriteAll<'_> {
        let file = &mut self.0;
        Box::pin(async move {
            file.write_all(&buf).await?;
            Ok(buf)
        })
    }

    fn flush(&mut self) -> Self::Flush<'_> {
        let file = &mut self.0;
        Box::pin(async move { file.flush().await })
    }

    fn sync_all(&mut self) -> Self::SyncAll<'_> {
        let file = &mut self.0;
        Box::pin(async move { file.sync_all().await })
    }
}

fn file_type(metadata: &std::fs::Metadata) -> FileType {
    let file_type = metadata.file_type();
    if file_type.is_file() {
        FileType::File
    } else if file_type.is_dir() {
        FileType::Directory
    } else if file_type.is_symlink() {
        FileType::Symlink
    } else {
        FileType::Other
    }
}

fn timeout_error(operation: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("timed out while {operation}"),
    )
}

fn spawn_error(context: &str, error: SpawnError) -> io::Error {
    io::Error::other(format!("{context}: {error:?}"))
}

fn join_error(context: &str, error: JoinError) -> io::Error {
    io::Error::other(format!("{context}: {error:?}"))
}

async fn demo() -> Result<(), Box<dyn std::error::Error>> {
    let executor = TokioExecutor;
    let local_executor = TokioLocalExecutor;
    let timer = TokioTimer;
    let fs = TokioFs;

    let output_dir = PathBuf::from("target/example-output");
    let output_path = output_dir.join("tokio_local.txt");

    fs.create_dir_all(&output_dir).await?;
    if fs.metadata(&output_path).await.is_ok() {
        fs.remove_file(&output_path).await?;
    }

    fs.write(&output_path, b"Tokio capability demo\n".to_vec())
        .await?;

    let send_task = spawn_send_demo(&executor, &timer)?;

    let local_log = Rc::new(RefCell::new(vec![String::from("LocalSet ready")]));
    let local_task = {
        let local_log = Rc::clone(&local_log);
        local_executor
            .spawn_local(async move {
                local_log
                    .borrow_mut()
                    .push(String::from("non-Send task started"));
                TokioTimer.sleep(Duration::from_millis(5)).await;
                local_log
                    .borrow_mut()
                    .push(String::from("non-Send task completed"));
                local_log.borrow().join(" -> ")
            })
            .map_err(|error| spawn_error("failed to spawn local task", error))?
    };

    executor
        .spawn_detached(async move {
            tokio::time::sleep(Duration::from_millis(1)).await;
        })
        .map_err(|error| spawn_error("failed to spawn detached task", error))?;

    let answer = send_task.await?;
    let local_summary = local_task
        .await
        .map_err(|error| join_error("local task failed", error))?;

    let mut file = fs
        .open(
            &output_path,
            OpenOptions {
                write: true,
                append: true,
                ..OpenOptions::default()
            },
        )
        .await?;
    file.write_all(format!("Send result: {answer}\n{local_summary}\n").into_bytes())
        .await?;
    file.flush().await?;
    file.sync_all().await?;

    let metadata = fs.metadata(&output_path).await?;
    assert_eq!(metadata.file_type, FileType::File);
    assert!(matches!(metadata.modified, Some(modified) if modified <= SystemTime::now()));

    let contents = timeout(&timer, Duration::from_secs(1), fs.read(&output_path))
        .await
        .map_err(|_| timeout_error("reading the output file"))??;
    let text = String::from_utf8(contents)?;
    assert!(text.contains("Send result: 42"));
    assert!(text.contains("non-Send task completed"));

    let mut reader = fs
        .open(
            &output_path,
            OpenOptions {
                read: true,
                ..OpenOptions::default()
            },
        )
        .await?;
    let (buffer, read) = reader.read(vec![0; metadata.len as usize]).await?;
    assert_eq!(String::from_utf8(buffer[..read].to_vec())?, text);

    fs.remove_file(&output_path).await?;
    Ok(())
}

fn spawn_send_demo<S, T>(
    spawner: &S,
    timer: &T,
) -> Result<impl Future<Output = Result<usize, io::Error>>, io::Error>
where
    S: SpawnSend,
    T: async_executor::time::Timer,
{
    let task = spawner
        .spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            21usize * 2
        })
        .map_err(|error| spawn_error("failed to spawn Send task", error))?;

    Ok(async move {
        timeout(timer, Duration::from_secs(1), task)
            .await
            .map_err(|_| timeout_error("waiting for a Send task"))?
            .map_err(|error| join_error("Send task failed", error))
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let local = LocalSet::new();
    local.run_until(demo()).await?;
    Ok(())
}
