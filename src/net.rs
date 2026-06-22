use super::Buffer;
use std::{
    future::Future,
    io,
    net::{Shutdown, SocketAddr},
};

/// A small TCP-focused networking surface for examples.
///
/// DNS, UDP, TLS, readiness APIs, socket options, and split halves are
/// intentionally left out of v1 because the target runtimes vary widely.
pub trait Net {
    /// TCP listener type returned by [`Net::tcp_bind`].
    type TcpListener: TcpListener<Stream = Self::TcpStream>;
    /// TCP stream type returned by [`Net::tcp_connect`] and listeners.
    type TcpStream: TcpStream;
    /// Future returned by [`Net::tcp_bind`].
    type TcpBind<'a>: Future<Output = io::Result<Self::TcpListener>> + 'a
    where
        Self: 'a;
    /// Future returned by [`Net::tcp_connect`].
    type TcpConnect<'a>: Future<Output = io::Result<Self::TcpStream>> + 'a
    where
        Self: 'a;

    /// Binds a TCP listener to the provided address.
    fn tcp_bind(&self, addr: SocketAddr) -> Self::TcpBind<'_>;
    /// Connects a TCP stream to the provided address.
    fn tcp_connect(&self, addr: SocketAddr) -> Self::TcpConnect<'_>;
}

/// TCP accept capability for the portable networking surface.
pub trait TcpListener {
    /// Stream type produced by accepted connections.
    type Stream: TcpStream;
    /// Future returned by [`TcpListener::accept`].
    type Accept<'a>: Future<Output = io::Result<(Self::Stream, SocketAddr)>> + 'a
    where
        Self: 'a;

    /// Returns the local socket address of the listener.
    fn local_addr(&self) -> io::Result<SocketAddr>;
    /// Accepts the next inbound connection.
    fn accept(&self) -> Self::Accept<'_>;
}

/// TCP stream capability for the portable networking surface.
pub trait TcpStream {
    /// Future returned by [`TcpStream::read`].
    type Read<'a>: Future<Output = io::Result<(Buffer, usize)>> + 'a
    where
        Self: 'a;
    /// Future returned by [`TcpStream::write_all`].
    type WriteAll<'a>: Future<Output = io::Result<Buffer>> + 'a
    where
        Self: 'a;
    /// Future returned by [`TcpStream::shutdown`].
    type Shutdown<'a>: Future<Output = io::Result<()>> + 'a
    where
        Self: 'a;

    /// Returns the local socket address of the stream.
    fn local_addr(&self) -> io::Result<SocketAddr>;
    /// Returns the remote peer socket address of the stream.
    fn peer_addr(&self) -> io::Result<SocketAddr>;

    /// Reads into the provided buffer and returns the buffer plus bytes read.
    fn read(&mut self, buf: Buffer) -> Self::Read<'_>;
    /// Writes the full buffer and returns ownership of it on success.
    fn write_all(&mut self, buf: Buffer) -> Self::WriteAll<'_>;
    /// Shuts down one or both halves of the connection.
    fn shutdown(&mut self, how: Shutdown) -> Self::Shutdown<'_>;
}
