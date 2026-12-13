//! Over a real pipe or socket, with a stand-in for the engine.

use std::time::Duration;

use lapis_hud_ipc::{spawn, ClientEvent, ClientOptions, IpcConfig};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::Receiver;
use tokio::time::timeout;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const PATIENCE: Duration = Duration::from_secs(10);

#[cfg(windows)]
mod engine {
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

    pub struct Engine {
        pub endpoint: String,
        next: NamedPipeServer,
    }

    impl Engine {
        pub fn bind() -> Self {
            let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
            let endpoint = format!(r"\\.\pipe\lapis-{:x}{nanos:x}", std::process::id());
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
        server.disconnect().unwrap();
    }
}

#[cfg(unix)]
mod engine {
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

async fn welcome<S: AsyncRead + AsyncWrite + Unpin>(stream: S) -> BufReader<S> {
    let mut stream = BufReader::new(stream);
    let mut hello = String::new();
    stream.read_line(&mut hello).await.unwrap();
    assert!(hello.contains(TOKEN) && hello.ends_with('\n'));
    let answer = concat!(
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1,"gameId":"g"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"suspended","params":{}}"#,
        "\n",
    );
    stream.write_all(answer.as_bytes()).await.unwrap();
    stream
}

async fn next(events: &mut Receiver<ClientEvent>) -> Option<ClientEvent> {
    timeout(PATIENCE, events.recv()).await.unwrap()
}

#[tokio::test]
async fn a_round_trip_survives_the_server_closing() {
    let mut engine = engine::Engine::bind();
    let config = IpcConfig::new(engine.endpoint.clone(), TOKEN).unwrap();
    let (handle, mut events) = spawn(config, ClientOptions::default());
    let connected = Some(ClientEvent::Connected {
        game_id: "g".into(),
    });

    for _ in 0..2 {
        let server = welcome(engine.accept().await).await;
        assert_eq!(next(&mut events).await, connected);
        assert_eq!(next(&mut events).await, Some(ClientEvent::Suspended));
        engine::hang_up(server.into_inner());
        assert_eq!(next(&mut events).await, Some(ClientEvent::Disconnected));
    }

    let _server = welcome(engine.accept().await).await;
    assert_eq!(next(&mut events).await, connected);
    timeout(PATIENCE, handle.shutdown()).await.unwrap();
}
