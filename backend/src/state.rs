//! Shared application state.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::{Mutex, Notify};

use crate::adapters::{self, AdapterContext, AdapterRef};
use crate::config::Config;
use crate::database::Db;
use crate::events::EventBus;
use crate::filesystem::SafePaths;
use crate::notification_delivery::webpush::VapidKeys;
use crate::plans::PlanStore;
use crate::sources::git::GitClient;
use crate::sources::http::HttpClient;

pub type AppState = Arc<Inner>;

pub struct Inner {
    pub config: Config,
    pub db: Db,
    pub adapters: Vec<AdapterRef>,
    pub safe: SafePaths,
    pub git: GitClient,
    pub http: HttpClient,
    pub events: EventBus,
    pub vapid: VapidKeys,
    pub plans: PlanStore,
    /// Serializes inventory scans.
    pub scan_lock: Mutex<()>,
    /// Serializes operations that modify files (install/update/remove/toggle).
    pub op_lock: Mutex<()>,
    /// Wakes the push delivery loop.
    pub delivery_wake: Notify,
    /// Wakes the scheduler (manual job runs, watcher events).
    pub scheduler_wake: Notify,
    pub instance_id: String,
    pub started_at: chrono::DateTime<chrono::Utc>,
    /// Background tasks register liveness here (job id -> last heartbeat).
    pub heartbeats: Mutex<HashMap<String, chrono::DateTime<chrono::Utc>>>,
    /// Batches whose worker has not finished yet (operations plus the
    /// follow-up inventory scan). Not persisted: after a restart nothing runs.
    pub active_batches: std::sync::Mutex<std::collections::HashSet<String>>,
}

impl Inner {
    pub fn adapter_context(&self) -> AdapterContext {
        AdapterContext { home: self.config.home.clone(), host_probe: adapters::host_probe::HostProbe::load(&self.config.host_probe_path()) }
    }

    pub fn adapter(&self, tool: crate::core::ToolId) -> Option<AdapterRef> {
        adapters::adapter_for(&self.adapters, tool)
    }
}

pub async fn build(config: Config) -> anyhow::Result<AppState> {
    std::fs::create_dir_all(&config.data_dir)?;
    for dir in [config.backups_dir(), config.staging_dir(), config.repo_cache_dir()] {
        std::fs::create_dir_all(dir)?;
    }
    let db = crate::database::connect(&config.db_path()).await?;
    build_with_db(config, db).await
}

pub async fn build_with_db(config: Config, db: Db) -> anyhow::Result<AppState> {
    std::fs::create_dir_all(&config.data_dir)?;
    let vapid = VapidKeys::load_or_create(&config.vapid_key_path())?;
    let http = HttpClient::new(db.clone(), config.github_token.clone())?;
    let git = GitClient::new(config.repo_cache_dir(), config.allow_local_sources);
    let safe = SafePaths::new(config.writable_roots());
    Ok(Arc::new(Inner {
        adapters: adapters::registry(),
        safe,
        git,
        http,
        events: EventBus::default(),
        vapid,
        plans: PlanStore::default(),
        scan_lock: Mutex::new(()),
        op_lock: Mutex::new(()),
        delivery_wake: Notify::new(),
        scheduler_wake: Notify::new(),
        instance_id: uuid::Uuid::new_v4().to_string(),
        started_at: chrono::Utc::now(),
        heartbeats: Mutex::new(HashMap::new()),
        active_batches: std::sync::Mutex::new(std::collections::HashSet::new()),
        config,
        db,
    }))
}
