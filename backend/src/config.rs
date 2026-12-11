//! Runtime configuration, read from environment variables.
//!
//! Inside Docker, host directories are bind-mounted at the *same absolute
//! path* they have on the host (see `docker-compose.yml`). That keeps every
//! path recorded by the AI tools valid inside the container without any
//! translation layer.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    /// Address the HTTP server binds to.
    pub bind: SocketAddr,
    /// Directory for the SQLite database, VAPID keys, backups and caches.
    pub data_dir: PathBuf,
    /// The host user's home directory (mounted at the same path).
    pub home: PathBuf,
    /// Roots under which projects may be registered (must be mounted).
    pub project_roots: Vec<PathBuf>,
    /// Extra writable roots, besides the per-tool directories under `home`.
    pub extra_roots: Vec<PathBuf>,
    /// Built frontend to serve; `None` serves only the API.
    pub static_dir: Option<PathBuf>,
    /// Optional access token required for every API call (LAN exposure).
    pub access_token: Option<String>,
    /// Host header values accepted (protects against DNS rebinding).
    pub allowed_hosts: Vec<String>,
    /// VAPID `sub` claim: a `mailto:` or `https:` contact for push services.
    pub vapid_subject: String,
    /// Optional GitHub token to raise API rate limits for update checks.
    pub github_token: Option<String>,
    /// Allows `file://` and local paths as install sources (tests/dev only).
    pub allow_local_sources: bool,
    /// Starts the background worker (disabled in some tests).
    pub worker_enabled: bool,
    /// Scheduler tick in seconds.
    pub tick_secs: u64,
    /// Starts filesystem watchers.
    pub watch_enabled: bool,
    /// Accepts push endpoints on hosts other than the known push services.
    pub push_allow_any_host: bool,
    /// Accepts http:// and loopback push endpoints. Tests only; never read
    /// from the environment.
    pub push_allow_insecure: bool,
    /// Whether GinHub may run official tool commands after confirmation
    /// (`GINHUB_HOST_COMMANDS`, default on).
    pub host_commands: bool,
    /// True when running in a container, where host programs can only be
    /// reached through the host agent.
    pub in_container: bool,
    /// Directories searched for tool programs when running on the host
    /// (`GINHUB_HOST_PATH`); `None` uses `PATH` plus the usual install
    /// folders under `home`.
    pub host_path: Option<Vec<PathBuf>>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn env_bool(name: &str, default: bool) -> bool {
    match env(name).as_deref() {
        Some("1" | "true" | "yes" | "on") => true,
        Some("0" | "false" | "no" | "off") => false,
        _ => default,
    }
}

fn split_paths(value: Option<String>) -> Vec<PathBuf> {
    value
        .map(|v| v.split([':', ';']).map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from).filter(|p| p.is_absolute()).collect())
        .unwrap_or_default()
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let bind = env("GINHUB_BIND").unwrap_or_else(|| "127.0.0.1:8484".into()).parse()?;
        let home = env("GINHUB_HOST_HOME")
            .or_else(|| env("HOME"))
            .map(PathBuf::from)
            .ok_or_else(|| anyhow::anyhow!("GINHUB_HOST_HOME (or HOME) must be set"))?;
        let data_dir = env("GINHUB_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("./data"));
        let mut allowed_hosts: Vec<String> = env("GINHUB_ALLOWED_HOSTS")
            .map(|v| v.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default();
        for default in ["localhost", "127.0.0.1", "[::1]"] {
            if !allowed_hosts.iter().any(|h| h == default) {
                allowed_hosts.push(default.to_string());
            }
        }
        Ok(Config {
            bind,
            data_dir,
            home,
            project_roots: split_paths(env("GINHUB_PROJECT_ROOTS")),
            extra_roots: split_paths(env("GINHUB_EXTRA_ROOTS")),
            static_dir: env("GINHUB_STATIC_DIR").map(PathBuf::from),
            access_token: env("GINHUB_ACCESS_TOKEN"),
            allowed_hosts,
            vapid_subject: env("GINHUB_VAPID_SUBJECT").unwrap_or_else(|| "https://github.com/lucasrbsouza/ginhub".into()),
            github_token: env("GITHUB_TOKEN").or_else(|| env("GINHUB_GITHUB_TOKEN")),
            allow_local_sources: env_bool("GINHUB_ALLOW_LOCAL_SOURCES", false),
            worker_enabled: env_bool("GINHUB_WORKER", true),
            tick_secs: env("GINHUB_TICK_SECS").and_then(|v| v.parse().ok()).unwrap_or(15).max(1),
            watch_enabled: env_bool("GINHUB_WATCH", true),
            push_allow_any_host: env_bool("GINHUB_PUSH_ALLOW_ANY_HOST", false),
            push_allow_insecure: false,
            host_commands: env_bool("GINHUB_HOST_COMMANDS", true),
            in_container: env_bool("GINHUB_IN_CONTAINER", false)
                || Path::new("/.dockerenv").exists()
                || Path::new("/run/.containerenv").exists(),
            host_path: env("GINHUB_HOST_PATH").map(|v| split_paths(Some(v))),
        })
    }

    /// A configuration suitable for tests: everything rooted in `root`.
    pub fn for_tests(root: &Path) -> Self {
        Config {
            bind: "127.0.0.1:0".parse().unwrap(),
            data_dir: root.join("data"),
            home: root.join("home"),
            project_roots: vec![root.join("projects")],
            extra_roots: vec![],
            static_dir: None,
            access_token: None,
            allowed_hosts: vec!["localhost".into(), "127.0.0.1".into()],
            vapid_subject: "mailto:test@example.com".into(),
            github_token: None,
            allow_local_sources: true,
            worker_enabled: false,
            tick_secs: 1,
            watch_enabled: false,
            push_allow_any_host: true,
            push_allow_insecure: true,
            host_commands: false,
            in_container: false,
            host_path: None,
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("ginhub.db")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    pub fn staging_dir(&self) -> PathBuf {
        self.data_dir.join("staging")
    }

    pub fn repo_cache_dir(&self) -> PathBuf {
        self.data_dir.join("repos")
    }

    pub fn vapid_key_path(&self) -> PathBuf {
        self.data_dir.join("vapid_private_key.pem")
    }

    pub fn host_probe_path(&self) -> PathBuf {
        self.data_dir.join("host-probe.json")
    }

    /// Folder shared with the host agent (requests, responses, heartbeat).
    pub fn host_agent_dir(&self) -> PathBuf {
        self.data_dir.join("host-agent")
    }

    /// Per-tool directories under the home directory that GinHub may modify.
    pub fn tool_roots(&self) -> Vec<PathBuf> {
        [".claude", ".codex", ".agents", ".config/opencode", ".gemini/config"].iter().map(|p| self.home.join(p)).collect()
    }

    /// Every root under which GinHub may write.
    pub fn writable_roots(&self) -> Vec<PathBuf> {
        let mut roots = self.tool_roots();
        roots.extend(self.project_roots.iter().cloned());
        roots.extend(self.extra_roots.iter().cloned());
        roots
    }
}
