use super::Buffer;
use std::{future::Future, io, path::Path, time::SystemTime};

/// Portable file-open flags for the small file system surface.
#[derive(Clone, Debug, Default)]
pub struct OpenOptions {
    /// Opens the file for reading.
    pub read: bool,
    /// Opens the file for writing.
    pub write: bool,
    /// Creates the file if it does not already exist.
    pub create: bool,
    /// Creates a new file and fails if it already exists.
    pub create_new: bool,
    /// Truncates the file to length zero on open.
    pub truncate: bool,
    /// Appends writes to the end of the file.
    pub append: bool,
}

/// Coarse file kinds returned by [`Metadata`].
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum FileType {
    /// A regular file.
    File,
    /// A directory.
    Directory,
    /// A symbolic link.
    Symlink,
    /// Any other backend-specific file kind.
    Other,
}

/// Minimal file metadata shared across runtimes.
#[derive(Clone, Debug)]
pub struct Metadata {
    /// The coarse file kind.
    pub file_type: FileType,
    /// The file length in bytes.
    pub len: u64,
    /// The last modification time when the backend can provide it.
    pub modified: Option<SystemTime>,
}

/// A small, example-oriented file system surface.
///
/// This deliberately avoids pretending that std-like file APIs, owned-buffer
/// runtimes, and DMA/direct-IO runtimes all share a full common file model.
pub trait FileSystem {
    /// File handle type returned by [`FileSystem::open`].
    type File: File;
    /// Future returned by [`FileSystem::open`].
    type Open<'a>: Future<Output = io::Result<Self::File>> + 'a
    where
        Self: 'a;
    /// Future returned by [`FileSystem::read`].
    type Read<'a>: Future<Output = io::Result<Vec<u8>>> + 'a
    where
        Self: 'a;
    /// Future returned by [`FileSystem::write`].
    type Write<'a>: Future<Output = io::Result<()>> + 'a
    where
        Self: 'a;
    /// Future returned by [`FileSystem::create_dir_all`].
    type CreateDirAll<'a>: Future<Output = io::Result<()>> + 'a
    where
        Self: 'a;
    /// Future returned by [`FileSystem::remove_file`].
    type RemoveFile<'a>: Future<Output = io::Result<()>> + 'a
    where
        Self: 'a;
    /// Future returned by [`FileSystem::metadata`].
    type Metadata<'a>: Future<Output = io::Result<Metadata>> + 'a
    where
        Self: 'a;

    /// Opens a file with the requested options.
    fn open(&self, path: &Path, options: OpenOptions) -> Self::Open<'_>;
    /// Reads a whole file into memory.
    fn read(&self, path: &Path) -> Self::Read<'_>;
    /// Writes the provided bytes to a file.
    fn write(&self, path: &Path, contents: Vec<u8>) -> Self::Write<'_>;
    /// Creates a directory and any missing parents.
    fn create_dir_all(&self, path: &Path) -> Self::CreateDirAll<'_>;
    /// Removes a file.
    fn remove_file(&self, path: &Path) -> Self::RemoveFile<'_>;
    /// Reads minimal metadata for a path.
    fn metadata(&self, path: &Path) -> Self::Metadata<'_>;
}

/// Small file handle capability used by the portable file API.
pub trait File {
    /// Future returned by [`File::read`].
    type Read<'a>: Future<Output = io::Result<(Buffer, usize)>> + 'a
    where
        Self: 'a;
    /// Future returned by [`File::write_all`].
    type WriteAll<'a>: Future<Output = io::Result<Buffer>> + 'a
    where
        Self: 'a;
    /// Future returned by [`File::flush`].
    type Flush<'a>: Future<Output = io::Result<()>> + 'a
    where
        Self: 'a;
    /// Future returned by [`File::sync_all`].
    type SyncAll<'a>: Future<Output = io::Result<()>> + 'a
    where
        Self: 'a;

    /// Reads into the provided buffer and returns the buffer plus bytes read.
    fn read(&mut self, buf: Buffer) -> Self::Read<'_>;
    /// Writes the full buffer and returns ownership of it on success.
    fn write_all(&mut self, buf: Buffer) -> Self::WriteAll<'_>;
    /// Flushes buffered writes.
    fn flush(&mut self) -> Self::Flush<'_>;
    /// Synchronizes file contents and metadata to stable storage when supported.
    fn sync_all(&mut self) -> Self::SyncAll<'_>;
}
