//! The built program, with a stand-in for the engine and no window.

use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use tokio::io::AsyncWriteExt;

#[path = "../../lapis-hud-ipc/tests/support/engine.rs"]
mod engine;

use engine::{hang_up, welcome, Engine, TOKEN};

/// lapis-core gives a companion 5 s to exit once its run is over (protocol/v1/lapis-companion.md,
/// Lifecycle), then kills it. Polling up to that limit, measured from the moment the engine
/// hangs up, keeps the assertion the spec makes without failing on a busy machine.
const COMPANION_LIMIT: Duration = Duration::from_secs(5);
const PATIENCE: Duration = Duration::from_secs(10);
/// The HUD stays up for a sync toast for 3 s after it sees the connection close
/// (`lapis_hud_ipc::POST_EXIT_LINGER`); it can't see it close before the hang-up, so it can't
/// be gone much sooner. Half a second less, as process start-up and polling blur the edges.
const LINGER_AT_LEAST: Duration = Duration::from_millis(2_500);
/// What the engine lets queued lines take to be read before it closes (lapis-rpc's write
/// linger); a named pipe drops what is unread when it is disconnected.
const FLUSH: Duration = Duration::from_secs(1);

/// Killed if a test fails with it still running.
struct Hud(Child);

impl Drop for Hud {
    fn drop(&mut self) {
        // It has usually exited already.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn command(data: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lapis-hud"));
    command
        .env_remove("LAPIS_IPC_ENDPOINT")
        .env_remove("LAPIS_IPC_TOKEN")
        .env("LAPIS_EXTENSION_DATA_DIR", data)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn start(engine: &Engine, data: &Path) -> Hud {
    let mut command = command(data);
    command
        .arg("--headless")
        .env("LAPIS_IPC_ENDPOINT", &engine.endpoint)
        .env("LAPIS_IPC_TOKEN", TOKEN);
    Hud(command.spawn().unwrap())
}

async fn exit_within(hud: &mut Hud, limit: Duration) -> ExitStatus {
    let from = Instant::now();
    loop {
        if let Some(status) = hud.0.try_wait().unwrap() {
            return status;
        }
        assert!(from.elapsed() < limit, "still running after {limit:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn log(data: &Path) -> String {
    let log = std::fs::read_to_string(data.join("hud.log")).unwrap();
    assert!(!log.contains(TOKEN), "the token is in the log");
    log
}

#[tokio::test]
async fn it_exits_once_the_run_is_over() {
    let data = tempfile::tempdir().unwrap();
    let mut engine = Engine::bind();
    let mut hud = start(&engine, data.path());
    let server = tokio::time::timeout(PATIENCE, engine.accept()).await;
    let server = welcome(server.unwrap()).await;

    hang_up(server.into_inner());
    let refusing = tokio::spawn(async move {
        loop {
            hang_up(engine.accept().await);
        }
    });
    let status = exit_within(&mut hud, COMPANION_LIMIT).await;
    refusing.abort();

    assert!(status.success(), "{status}");
    assert!(log(data.path()).contains("RunOver"));
}

#[tokio::test]
async fn a_final_sync_toast_keeps_it_up_but_not_past_the_companion_limit() {
    let data = tempfile::tempdir().unwrap();
    let mut engine = Engine::bind();
    let mut hud = start(&engine, data.path());
    let server = tokio::time::timeout(PATIENCE, engine.accept()).await;
    let mut server = welcome(server.unwrap()).await;
    let synced = r#"{"jsonrpc":"2.0","method":"syncStateChanged","params":{"state":"synced","dataset":"saves","remote":"My bucket"}}"#;
    server
        .write_all(format!("{synced}\n").as_bytes())
        .await
        .unwrap();
    server.flush().await.unwrap();
    tokio::time::sleep(FLUSH).await;

    let hung_up = Instant::now();
    hang_up(server.into_inner());
    let refusing = tokio::spawn(async move {
        loop {
            hang_up(engine.accept().await);
        }
    });
    let status = exit_within(&mut hud, COMPANION_LIMIT).await;
    let lasted = hung_up.elapsed();
    refusing.abort();

    assert!(status.success(), "{status}");
    assert!(lasted >= LINGER_AT_LEAST, "gone after {lasted:?}");
    let log = log(data.path());
    assert!(log.contains("RunOver"));
    assert!(!log.contains("My bucket"), "a sync notice was logged");
}

#[tokio::test]
async fn it_exits_once_the_engine_is_gone() {
    let data = tempfile::tempdir().unwrap();
    let mut engine = Engine::bind();
    let mut hud = start(&engine, data.path());
    let server = tokio::time::timeout(PATIENCE, engine.accept()).await;
    let server = welcome(server.unwrap()).await;

    drop(engine);
    hang_up(server.into_inner());
    let status = exit_within(&mut hud, COMPANION_LIMIT).await;

    assert!(status.success(), "{status}");
    assert!(log(data.path()).contains("Unreachable"));
}

#[cfg(unix)]
#[tokio::test]
async fn it_exits_cleanly_when_told_to() {
    let data = tempfile::tempdir().unwrap();
    let mut engine = Engine::bind();
    let mut hud = start(&engine, data.path());
    let server = tokio::time::timeout(PATIENCE, engine.accept()).await;
    let _server = welcome(server.unwrap()).await;

    let pid = hud.0.id().to_string();
    let killed = Command::new("kill").args(["-TERM", &pid]).status().unwrap();
    assert!(killed.success());
    let status = exit_within(&mut hud, COMPANION_LIMIT).await;

    assert!(status.success(), "{status}");
    assert!(log(data.path()).contains("Signal"));
}

#[tokio::test]
async fn without_lapis_it_exits_at_once() {
    let data = tempfile::tempdir().unwrap();
    let mut hud = Hud(command(data.path()).spawn().unwrap());

    let status = exit_within(&mut hud, COMPANION_LIMIT).await;

    assert!(status.success(), "{status}");
    assert!(log(data.path()).contains("running without Lapis"));
}

#[tokio::test]
async fn a_bad_configuration_is_an_error_that_shows_no_value() {
    let data = tempfile::tempdir().unwrap();
    let mut command = command(data.path());
    command
        .env("LAPIS_IPC_ENDPOINT", "not-an-endpoint")
        .env("LAPIS_IPC_TOKEN", TOKEN);
    let mut hud = Hud(command.spawn().unwrap());

    let status = exit_within(&mut hud, COMPANION_LIMIT).await;

    assert!(!status.success());
    assert!(!log(data.path()).contains("not-an-endpoint"));
}

#[tokio::test]
async fn a_snapshot_is_a_png() {
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join("toasts.png");
    let mut command = command(data.path());
    command.arg("--snapshot").arg(&file);
    let mut hud = Hud(command.spawn().unwrap());

    let status = exit_within(&mut hud, PATIENCE).await;

    assert!(status.success(), "{status}");
    let picture = image::open(&file).unwrap();
    assert_eq!(picture.width(), 380);
}
