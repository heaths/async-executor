use async_executor::{
    Buffer,
    executor::{JoinError, SpawnError, SpawnSend},
    fs::{File as _, FileSystem, FileType, Metadata, OpenOptions},
    time::{self, Clock, Timer},
};
use async_std::{
    io::{ReadExt, WriteExt},
    task,
};
use std::{
    future::Future,
    io,
    path::{Path, PathBuf},
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};

type BoxIoFuture<'a, T> = Pin<Box<dyn Future<Output = io::Result<T>> + 'a>>;

#[derive(Clone, Copy, Default)]
struct AsyncStd;

struct AsyncStdJoin<T>(task::JoinHandle<T>);

struct AsyncStdFile(async_std::fs::File);

impl<T> Future for AsyncStdJoin<T> {
    type Output = Result<T, JoinError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        unsafe { self.map_unchecked_mut(|this| &mut this.0) }
            .poll(cx)
            .map(Ok)
    }
}

impl SpawnSend for AsyncStd {
    type Join<T>
        = AsyncStdJoin<T>
    where
        T: Send + 'static;

    fn spawn<F>(&self, future: F) -> Result<Self::Join<F::Output>, SpawnError>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        Ok(AsyncStdJoin(task::spawn(future)))
    }

    fn spawn_detached<F>(&self, future: F) -> Result<(), SpawnError>
    where
        F: Future<Output = ()> + Send + 'static,
    {
        task::spawn(future);
        Ok(())
    }
}

impl Clock for AsyncStd {}

impl Timer for AsyncStd {
    fn sleep(&self, duration: Duration) -> async_executor::time::TimeFuture<'_> {
        Box::pin(async move {
            task::sleep(duration).await;
        })
    }
}

impl FileSystem for AsyncStd {
    type File = AsyncStdFile;
    type Open<'a> = BoxIoFuture<'a, Self::File>;
    type Read<'a> = BoxIoFuture<'a, Vec<u8>>;
    type Write<'a> = BoxIoFuture<'a, ()>;
    type CreateDirAll<'a> = BoxIoFuture<'a, ()>;
    type RemoveFile<'a> = BoxIoFuture<'a, ()>;
    type Metadata<'a> = BoxIoFuture<'a, Metadata>;

    fn open(&self, path: &Path, options: OpenOptions) -> Self::Open<'_> {
        let path = path.to_path_buf();
        Box::pin(async move {
            let mut open = async_std::fs::OpenOptions::new();
            open.read(options.read)
                .write(options.write)
                .create(options.create)
                .create_new(options.create_new)
                .truncate(options.truncate)
                .append(options.append);
            open.open(path).await.map(AsyncStdFile)
        })
    }

    fn read(&self, path: &Path) -> Self::Read<'_> {
        let path = path.to_path_buf();
        Box::pin(async move { async_std::fs::read(path).await })
    }

    fn write(&self, path: &Path, contents: Vec<u8>) -> Self::Write<'_> {
        let path = path.to_path_buf();
        Box::pin(async move { async_std::fs::write(path, contents).await })
    }

    fn create_dir_all(&self, path: &Path) -> Self::CreateDirAll<'_> {
        let path = path.to_path_buf();
        Box::pin(async move { async_std::fs::create_dir_all(path).await })
    }

    fn remove_file(&self, path: &Path) -> Self::RemoveFile<'_> {
        let path = path.to_path_buf();
        Box::pin(async move { async_std::fs::remove_file(path).await })
    }

    fn metadata(&self, path: &Path) -> Self::Metadata<'_> {
        let path = path.to_path_buf();
        Box::pin(async move {
            let metadata = async_std::fs::metadata(path).await?;
            Ok(map_metadata(metadata))
        })
    }
}

impl async_executor::fs::File for AsyncStdFile {
    type Read<'a> = BoxIoFuture<'a, (Buffer, usize)>;
    type WriteAll<'a> = BoxIoFuture<'a, Buffer>;
    type Flush<'a> = BoxIoFuture<'a, ()>;
    type SyncAll<'a> = BoxIoFuture<'a, ()>;

    fn read(&mut self, mut buf: Buffer) -> Self::Read<'_> {
        Box::pin(async move {
            let read = self.0.read(&mut buf).await?;
            Ok((buf, read))
        })
    }

    fn write_all(&mut self, buf: Buffer) -> Self::WriteAll<'_> {
        Box::pin(async move {
            self.0.write_all(&buf).await?;
            Ok(buf)
        })
    }

    fn flush(&mut self) -> Self::Flush<'_> {
        Box::pin(async move { self.0.flush().await })
    }

    fn sync_all(&mut self) -> Self::SyncAll<'_> {
        Box::pin(async move { self.0.sync_all().await })
    }
}

fn map_metadata(metadata: std::fs::Metadata) -> Metadata {
    let file_type = metadata.file_type();
    let file_type = if file_type.is_file() {
        FileType::File
    } else if file_type.is_dir() {
        FileType::Directory
    } else if file_type.is_symlink() {
        FileType::Symlink
    } else {
        FileType::Other
    };

    Metadata {
        file_type,
        len: metadata.len(),
        modified: metadata.modified().ok(),
    }
}

fn join_error(error: JoinError) -> io::Error {
    io::Error::other(format!("task failed: {error:?}"))
}

fn spawn_error(error: SpawnError) -> io::Error {
    io::Error::other(format!("spawn failed: {error:?}"))
}

#[async_std::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = AsyncStd;
    let dir = PathBuf::from("target/async-execution-examples");
    let path = dir.join("async_std_timeout_fs.txt");

    runtime.create_dir_all(&dir).await?;

    let mut file = runtime
        .open(
            &path,
            OpenOptions {
                write: true,
                create: true,
                truncate: true,
                ..OpenOptions::default()
            },
        )
        .await?;
    let payload = b"hello from async-std via async-execution\n".to_vec();
    let _payload = file.write_all(payload.clone()).await?;
    file.flush().await?;
    file.sync_all().await?;

    let payload_len = spawn_payload_len(&runtime, &runtime, payload.len()).await?;

    let contents = match time::timeout(&runtime, Duration::from_secs(1), runtime.read(&path)).await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => return Err(error.into()),
        Err(elapsed) => {
            return Err(
                io::Error::other(format!("read timed out at {:?}", elapsed.deadline)).into(),
            );
        }
    };

    let metadata = runtime.metadata(&path).await?;
    assert_eq!(metadata.file_type, FileType::File);
    assert_eq!(payload_len, contents.len());
    assert_eq!(metadata.len, contents.len() as u64);

    let slow_result = time::timeout(&runtime, Duration::from_millis(10), async {
        runtime.sleep(Duration::from_millis(25)).await;
    })
    .await;
    assert!(slow_result.is_err(), "slow operation should time out");

    runtime.remove_file(&path).await?;

    println!(
        "read {} bytes with a spawned task, then observed a timeout on a slower operation",
        contents.len()
    );
    Ok(())
}

async fn spawn_payload_len<S, T>(spawner: &S, timer: &T, expected_len: usize) -> io::Result<usize>
where
    S: SpawnSend,
    T: Timer,
{
    let payload_len_task = spawner
        .spawn(async move {
            task::sleep(Duration::from_millis(5)).await;
            expected_len
        })
        .map_err(spawn_error)?;

    match time::timeout(timer, Duration::from_secs(1), payload_len_task).await {
        Ok(Ok(len)) => Ok(len),
        Ok(Err(error)) => Err(join_error(error)),
        Err(elapsed) => Err(io::Error::other(format!(
            "task timed out at {:?}",
            elapsed.deadline
        ))),
    }
}
