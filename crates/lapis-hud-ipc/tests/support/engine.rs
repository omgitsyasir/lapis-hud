//! A stand-in for the engine on a real pipe or socket. `lapis-hud-app` uses it too.
#![allow(dead_code)]

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

pub const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[cfg(windows)]
mod platform {
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    pub struct Engine {
        pub endpoint: String,
        next: NamedPipeServer,
    }

    impl Engine {
        pub fn bind() -> Self {
            // The clock alone is too coarse to tell apart tests that start together.
            static BOUND: AtomicU32 = AtomicU32::new(0);
            let count = BOUND.fetch_add(1, Ordering::Relaxed);
            let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
            let process = std::process::id();
            let endpoint = format!(r"\\.\pipe\lapis-{process:x}-{count}-{nanos:x}");
            let next = ServerOptions::new()
                .first_pipe_instance(true)
                .create(&endpoint)
                .unwrap();
            Self { endpoint, next }
        }

        pub async fn accept(&mut self) -> NamedPipeServer {
            self.next.connect().await.unwrap();
            // The next instance comes first, so the name is never without one.
            let next = ServerOptions::new().create(&self.endpoint).unwrap();
            std::mem::replace(&mut self.next, next)
        }
    }

    /// As the engine does it.
    pub fn hang_up(server: NamedPipeServer) {
        // Fails only for a client that has already gone.
        let _ = server.disconnect();
    }
}

#[cfg(unix)]
mod platform {
    use tokio::net::{UnixListener, UnixStream};

    pub struct Engine {
        pub endpoint: String,
        listener: UnixListener,
        _folder: tempfile::TempDir,
    }

    impl Engine {
        pub fn bind() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("lapis.sock");
            let listener = UnixListener::bind(&path).unwrap();
            Self {
                endpoint: path.to_str().unwrap().to_owned(),
                listener,
                _folder: folder,
            }
        }

        pub async fn accept(&mut self) -> UnixStream {
            self.listener.accept().await.unwrap().0
        }
    }

    /// As the engine does it.
    pub fn hang_up(server: UnixStream) {
        drop(server);
    }
}

pub use platform::{hang_up, Engine};

/// Reads the hello, lets the client in (answering the hello's own id) and tells it the game
/// is suspended.
pub async fn welcome<S: AsyncRead + AsyncWrite + Unpin>(stream: S) -> BufReader<S> {
    let mut stream = BufReader::new(stream);
    let mut hello = String::new();
    stream.read_line(&mut hello).await.unwrap();
    assert!(hello.contains(TOKEN) && hello.ends_with('\n'));
    let hello: serde_json::Value = serde_json::from_str(&hello).unwrap();
    let id = &hello["id"];
    let answer = format!(
        concat!(
            r#"{{"jsonrpc":"2.0","id":{},"result":{{"protocolVersion":1,"gameId":"g"}}}}"#,
            "\n",
            r#"{{"jsonrpc":"2.0","method":"suspended","params":{{}}}}"#,
            "\n",
        ),
        id
    );
    stream.write_all(answer.as_bytes()).await.unwrap();
    stream
}

/// Reads the hello and lets the client in with `protocolMinor` `minor` (IPC 1.3), saying
/// nothing more.
pub async fn welcome_minor<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    minor: u32,
) -> BufReader<S> {
    let mut stream = BufReader::new(stream);
    let mut hello = String::new();
    stream.read_line(&mut hello).await.unwrap();
    assert!(hello.contains(TOKEN) && hello.ends_with('\n'));
    let hello: serde_json::Value = serde_json::from_str(&hello).unwrap();
    let result = serde_json::json!({"protocolVersion": 1, "protocolMinor": minor, "gameId": "g"});
    let answer = serde_json::json!({"jsonrpc": "2.0", "id": hello["id"], "result": result});
    let answer = format!("{answer}\n");
    stream.write_all(answer.as_bytes()).await.unwrap();
    stream
}
