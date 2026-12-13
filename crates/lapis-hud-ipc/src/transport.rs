//! Opening the local pipe or socket.

use std::future::Future;
use std::io;

use tokio::io::{AsyncRead, AsyncWrite};

/// Where connections come from, so that tests can stand in for the engine.
pub(crate) trait Connect: Send + Sync + 'static {
    type Stream: AsyncRead + AsyncWrite + Unpin + Send + 'static;

    fn connect(&self) -> impl Future<Output = io::Result<Self::Stream>> + Send;
}

/// The engine's endpoint on this machine.
#[derive(Debug)]
pub(crate) struct PlatformConnector {
    pub(crate) endpoint: String,
}

#[cfg(windows)]
impl Connect for PlatformConnector {
    type Stream = tokio::net::windows::named_pipe::NamedPipeClient;

    async fn connect(&self) -> io::Result<Self::Stream> {
        // The default lets a server identify us, not act as us. A busy pipe fails like any
        // other attempt and is tried again after the backoff.
        tokio::net::windows::named_pipe::ClientOptions::new().open(&self.endpoint)
    }
}

#[cfg(unix)]
impl Connect for PlatformConnector {
    type Stream = tokio::net::UnixStream;

    async fn connect(&self) -> io::Result<Self::Stream> {
        tokio::net::UnixStream::connect(&self.endpoint).await
    }
}
