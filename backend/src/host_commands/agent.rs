//! Host agent: runs [`HostCommand`]s on the host for a GinHub container.
//!
//! The container and the agent share GinHub's data folder (already mounted
//! for the database), so they talk through files instead of a network port:
//!
//! ```text
//! data/host-agent/agent.json            heartbeat, rewritten every few seconds
//! data/host-agent/requests/<id>.json    written by GinHub
//! data/host-agent/active/<id>.json      claimed by the agent (rename)
//! data/host-agent/responses/<id>.json   written by the agent
//! ```
//!
//! The agent accepts only the structured commands of [`HostCommand`], checks
//! them again with the same validation, refuses stale requests and files not
//! owned by its user, runs one command at a time without a shell, and never
//! runs as root. It also refreshes `data/host-probe.json` with the versions of
//! the installed tools, which the container cannot read by itself.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{CommandOutput, HostCommand};

/// A heartbeat older than this means the agent is not running.
const FRESH_SECS: i64 = 30;
/// Requests older than this are not executed (e.g. queued while the agent was off).
const MAX_REQUEST_AGE_SECS: i64 = 120;
const HEARTBEAT_EVERY: Duration = Duration::from_secs(5);
const PROBE_EVERY: Duration = Duration::from_secs(300);
const POLL: Duration = Duration::from_millis(400);

/// Version of the request format. GinHub refuses to use an agent with an
/// older one: it would ignore fields it does not know, such as the target
/// version of `opencode upgrade`.
pub const PROTOCOL: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Heartbeat {
    pub version: String,
    pub pid: u32,
    pub os: String,
    pub started_at: DateTime<Utc>,
    pub heartbeat_at: DateTime<Utc>,
    /// Written when the agent stops, so GinHub reports "not running" (not
    /// "not installed") without waiting for the heartbeat to age.
    #[serde(default)]
    pub stopped: bool,
    /// [`PROTOCOL`] of the agent; 1 for agents that did not write it.
    #[serde(default = "first_protocol")]
    pub protocol: u32,
}

fn first_protocol() -> u32 {
    1
}

impl Heartbeat {
    pub fn is_fresh(&self) -> bool {
        !self.stopped && (Utc::now() - self.heartbeat_at).num_seconds() < FRESH_SECS
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Request {
    id: String,
    created_at: DateTime<Utc>,
    command: HostCommand,
}

#[derive(Debug, Serialize, Deserialize)]
struct Response {
    id: String,
    output: Option<CommandOutput>,
    error: Option<String>,
}

fn heartbeat_path(dir: &Path) -> PathBuf {
    dir.join("agent.json")
}

pub fn read_heartbeat(dir: &Path) -> Option<Heartbeat> {
    serde_json::from_str(&std::fs::read_to_string(heartbeat_path(dir)).ok()?).ok()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, path)
}

fn ensure_dirs(dir: &Path) -> std::io::Result<()> {
    for sub in ["", "requests", "active", "responses"] {
        let d = dir.join(sub);
        std::fs::create_dir_all(&d)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

/// GinHub side: queues `cmd` for the agent and waits for its result.
pub async fn submit(dir: &Path, cmd: &HostCommand) -> anyhow::Result<CommandOutput> {
    std::fs::create_dir_all(dir.join("requests"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let request = Request { id: id.clone(), created_at: Utc::now(), command: cmd.clone() };
    let req_path = dir.join("requests").join(format!("{id}.json"));
    write_atomic(&req_path, &serde_json::to_vec(&request)?)?;
    let resp_path = dir.join("responses").join(format!("{id}.json"));
    let deadline = tokio::time::Instant::now() + cmd.timeout() + Duration::from_secs(60);
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Ok(text) = std::fs::read_to_string(&resp_path) {
            let _ = std::fs::remove_file(&resp_path);
            let resp: Response = serde_json::from_str(&text)?;
            return match (resp.output, resp.error) {
                (Some(out), _) => Ok(out),
                (None, Some(e)) => Err(anyhow::anyhow!("host agent: {e}")),
                (None, None) => Err(anyhow::anyhow!("host agent returned an empty response")),
            };
        }
        let unclaimed = req_path.exists();
        let alive = read_heartbeat(dir).is_some_and(|h| h.is_fresh());
        if unclaimed && !alive {
            let _ = std::fs::remove_file(&req_path);
            anyhow::bail!("the host agent is not running");
        }
        if tokio::time::Instant::now() > deadline {
            let _ = std::fs::remove_file(&req_path);
            anyhow::bail!("the host agent did not answer in time");
        }
    }
}

#[cfg(unix)]
fn current_uid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

#[cfg(unix)]
fn owned_by_me(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).map(|m| m.is_file() && m.uid() == current_uid()).unwrap_or(false)
}

#[cfg(not(unix))]
fn owned_by_me(path: &Path) -> bool {
    std::fs::symlink_metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

/// Where the agent looks for programs and which home folder it uses.
pub struct AgentOptions {
    pub data_dir: PathBuf,
    pub home: PathBuf,
    pub dirs: Vec<PathBuf>,
}

async fn refresh_probe(opts: &AgentOptions) {
    let probe = crate::adapters::host_probe::collect(&opts.home, &opts.dirs).await;
    if let Err(e) = crate::adapters::host_probe::write(&opts.data_dir.join("host-probe.json"), &probe) {
        tracing::warn!(error = %e, "cannot write host-probe.json");
    }
}

async fn handle(opts: &AgentOptions, active: &Path) -> Response {
    let id = active.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let fail = |e: String| Response { id: id.clone(), output: None, error: Some(e) };
    if !owned_by_me(active) {
        return fail("request file is not owned by the agent's user".into());
    }
    let req: Request = match std::fs::read_to_string(active).map_err(anyhow::Error::from).and_then(|t| Ok(serde_json::from_str(&t)?)) {
        Ok(r) => r,
        Err(e) => return fail(format!("unreadable request: {e}")),
    };
    if req.id != id {
        return fail("request id does not match its file".into());
    }
    let age = (Utc::now() - req.created_at).num_seconds();
    if !(-60..=MAX_REQUEST_AGE_SECS).contains(&age) {
        return fail("the request expired before the agent could run it".into());
    }
    if let Err(e) = req.command.validate() {
        return fail(format!("rejected: {e}"));
    }
    tracing::info!(id = %id, command = %req.command.display(), "running");
    let result = super::run_local(&req.command, &opts.home, &opts.dirs, "host_agent").await;
    match &result {
        Ok(out) => tracing::info!(id = %id, exit_code = ?out.exit_code, timed_out = out.timed_out, "finished"),
        Err(e) => tracing::warn!(id = %id, error = %e, "failed to run"),
    }
    if matches!(req.command, HostCommand::ToolUpdate { .. }) {
        refresh_probe(opts).await;
    }
    match result {
        Ok(out) => Response { id, output: Some(out), error: None },
        Err(e) => fail(format!("{e:#}")),
    }
}

/// Agent main loop; returns when `shutdown` resolves.
pub async fn serve(opts: AgentOptions, shutdown: impl std::future::Future<Output = ()>) -> anyhow::Result<()> {
    #[cfg(unix)]
    if current_uid() == 0 {
        anyhow::bail!("refusing to run as root: start the host agent as the user who owns the AI tools");
    }
    let dir = opts.data_dir.join("host-agent");
    ensure_dirs(&dir)?;
    // Commands interrupted by a previous stop are reported as failed, not re-run.
    for entry in std::fs::read_dir(dir.join("active"))?.flatten() {
        let path = entry.path();
        if let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) {
            let resp = Response { id: id.clone(), output: None, error: Some("the host agent stopped while running this command".into()) };
            let _ = write_atomic(&dir.join("responses").join(format!("{id}.json")), &serde_json::to_vec(&resp)?);
        }
        let _ = std::fs::remove_file(path);
    }
    let started_at = Utc::now();
    let beat = |at: DateTime<Utc>| Heartbeat {
        version: env!("CARGO_PKG_VERSION").into(),
        pid: std::process::id(),
        os: std::env::consts::OS.into(),
        started_at,
        heartbeat_at: at,
        stopped: false,
        protocol: PROTOCOL,
    };
    write_atomic(&heartbeat_path(&dir), &serde_json::to_vec(&beat(Utc::now()))?)?;
    tracing::info!(data_dir = %opts.data_dir.display(), "host agent started");
    refresh_probe(&opts).await;

    tokio::pin!(shutdown);
    let mut last_beat = tokio::time::Instant::now();
    let mut last_probe = tokio::time::Instant::now();
    loop {
        tokio::select! {
            _ = &mut shutdown => break,
            _ = tokio::time::sleep(POLL) => {}
        }
        if last_beat.elapsed() >= HEARTBEAT_EVERY {
            write_atomic(&heartbeat_path(&dir), &serde_json::to_vec(&beat(Utc::now()))?)?;
            last_beat = tokio::time::Instant::now();
        }
        if last_probe.elapsed() >= PROBE_EVERY {
            refresh_probe(&opts).await;
            last_probe = tokio::time::Instant::now();
        }
        let mut pending: Vec<PathBuf> = std::fs::read_dir(dir.join("requests"))?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        pending.sort();
        for req in pending {
            let Some(name) = req.file_name().map(|n| n.to_owned()) else { continue };
            let active = dir.join("active").join(&name);
            // Claim it; another agent instance may have been faster.
            if std::fs::rename(&req, &active).is_err() {
                continue;
            }
            let resp = handle(&opts, &active).await;
            let _ = write_atomic(&dir.join("responses").join(&name), &serde_json::to_vec(&resp)?);
            let _ = std::fs::remove_file(&active);
            write_atomic(&heartbeat_path(&dir), &serde_json::to_vec(&beat(Utc::now()))?)?;
            last_beat = tokio::time::Instant::now();
        }
    }
    let last = Heartbeat { stopped: true, ..beat(Utc::now()) };
    let _ = write_atomic(&heartbeat_path(&dir), &serde_json::to_vec(&last)?);
    tracing::info!("host agent stopped");
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::core::ToolId;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn round_trip_through_the_agent() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = bin.join("codex");
        std::fs::write(&script, "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'codex-cli 9.9.9'; else echo \"ran:$*\"; fi\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let data = root.path().join("data");
        let opts = AgentOptions { data_dir: data.clone(), home: root.path().to_path_buf(), dirs: vec![bin] };
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let agent = tokio::spawn(serve(opts, async move {
            let _ = rx.await;
        }));
        let dir = data.join("host-agent");
        for _ in 0..50 {
            if read_heartbeat(&dir).is_some_and(|h| h.is_fresh()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let out = submit(&dir, &HostCommand::tool_update(ToolId::Codex, None).unwrap()).await.unwrap();
        assert!(out.success(), "{out:?}");
        assert_eq!(out.stdout.trim(), "ran:update");
        assert_eq!(out.via, "host_agent");
        // The agent refreshed the version probe after the tool update.
        let probe = crate::adapters::host_probe::HostProbe::load(&data.join("host-probe.json")).unwrap();
        assert_eq!(probe.version("codex").unwrap().0, "9.9.9");

        // A command outside the catalogue is refused even if written by hand.
        let forged = r#"{"id":"x","created_at":"2099-01-01T00:00:00Z","command":{"type":"shell","line":"rm -rf ~"}}"#;
        std::fs::write(dir.join("requests/x.json"), forged).unwrap();
        for _ in 0..50 {
            if dir.join("responses/x.json").exists() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let resp: Response = serde_json::from_str(&std::fs::read_to_string(dir.join("responses/x.json")).unwrap()).unwrap();
        assert!(resp.output.is_none());
        assert!(resp.error.unwrap().contains("unreadable request"));

        tx.send(()).unwrap();
        agent.await.unwrap().unwrap();
        let last = read_heartbeat(&dir).unwrap();
        assert!(last.stopped && !last.is_fresh(), "a stopped agent is reported as not running");
        let err = submit(&dir, &HostCommand::tool_update(ToolId::Codex, None).unwrap()).await.unwrap_err();
        assert!(err.to_string().contains("not running"));
    }
}
