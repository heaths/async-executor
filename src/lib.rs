#![doc = include_str!("../README.md")]

/// Task spawning capabilities shared across async runtimes.
pub mod executor;
/// Small, example-oriented file system traits.
pub mod fs;
/// Small, TCP-oriented networking traits.
pub mod net;
/// Time, timer, timeout, and budget traits.
pub mod time;

mod future;

/// Simple buffer used in `fs` and `net` modules.
pub type Buffer = Vec<u8>;
