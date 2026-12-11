//! Tool adapters.
//!
//! Each supported AI tool has its own adapter implementing [`ToolAdapter`].
//! Adapters only *describe* what to do (paths, config edits, commands); the
//! installation, removal and update services execute those descriptions with
//! backups and verification. Nothing here assumes that a mechanism of one
//! tool exists in another — see `docs/ADAPTERS.md` for sources.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::{DateConfidence, Format, InstallStatus, Kind, Mechanism, Origin, RefKind, Scope, ToolId};
use crate::filesystem::config_edit::ConfigEdit;

pub mod antigravity;
pub mod claude_code;
pub mod codex;
pub mod common;
pub mod host_probe;
pub mod opencode;

/// Context handed to adapters.
#[derive(Debug, Clone)]
pub struct AdapterContext {
    pub home: PathBuf,
    pub host_probe: Option<host_probe::HostProbe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRef {
    pub id: String,
    pub path: PathBuf,
}

/// Where a package came from, with the evidence used to determine it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SourceInfo {
    pub url: String,
    pub ref_name: Option<String>,
    pub ref_kind: Option<RefKind>,
    pub commit: Option<String>,
    pub subpath: Option<String>,
    pub evidence: String,
    /// Git tree hash of the package folder, when the installer recorded it.
    pub tree_hash: Option<String>,
}

/// An installation found on disk by an adapter.
#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredInstallation {
    pub tool: ToolId,
    pub kind: Kind,
    pub scope: Scope,
    pub project_path: Option<PathBuf>,
    pub path: PathBuf,
    pub tool_key: Option<String>,
    pub origin: Origin,
    pub format: Format,
    pub name: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub version_source: Option<String>,
    pub status: InstallStatus,
    pub status_detail: Option<String>,
    pub read_only: bool,
    pub source: Option<SourceInfo>,
    pub installed_at: Option<DateTime<Utc>>,
    pub installed_at_confidence: DateConfidence,
    pub installed_at_source: Option<String>,
    pub last_modified_at: Option<DateTime<Utc>>,
    pub homepage: Option<String>,
    pub license: Option<String>,
    pub metadata: Value,
}

impl DiscoveredInstallation {
    /// Stable identity of the (tool, location) pair.
    pub fn natural_key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.tool,
            self.scope,
            self.project_path.as_deref().map(|p| p.display().to_string()).unwrap_or_default(),
            self.tool_key.as_deref().unwrap_or(""),
            self.path.display()
        )
    }
}

/// A configuration problem worth surfacing (invalid JSON, missing files...).
#[derive(Debug, Clone, Serialize)]
pub struct DiscoveryProblem {
    pub tool: ToolId,
    pub file: PathBuf,
    pub message: String,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct DiscoveryResult {
    pub installations: Vec<DiscoveredInstallation>,
    pub problems: Vec<DiscoveryProblem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfigDirInfo {
    pub label: String,
    pub path: PathBuf,
    pub exists: bool,
    pub writable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolDetection {
    pub tool: ToolId,
    pub detected: bool,
    pub version: Option<String>,
    pub version_source: Option<String>,
    pub config_dirs: Vec<ConfigDirInfo>,
}

/// How an operation is carried out for a given tool.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "mechanism", rename_all = "snake_case")]
pub enum Resolution<T> {
    /// GinHub performs it.
    Hub(T),
    /// The tool's own CLI/UI must perform it; commands are shown, never run.
    Command { commands: Vec<String>, reason: String },
    /// No documented mechanism exists.
    Unsupported { reason: String },
}

impl<T> Resolution<T> {
    pub fn mechanism(&self) -> Mechanism {
        match self {
            Resolution::Hub(_) => Mechanism::Hub,
            Resolution::Command { .. } => Mechanism::Command,
            Resolution::Unsupported { .. } => Mechanism::Unsupported,
        }
    }
}

/// Minimal view of a stored installation used by adapters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallationView {
    pub tool: ToolId,
    pub kind: Kind,
    pub scope: Scope,
    pub project_path: Option<PathBuf>,
    pub path: PathBuf,
    pub tool_key: Option<String>,
    pub origin: Origin,
    pub format: Format,
    pub name: String,
    pub read_only: bool,
    pub metadata: Value,
}

/// What a removal touches.
#[derive(Debug, Clone, Serialize)]
pub struct RemovalSpec {
    pub paths: Vec<PathBuf>,
    pub config_edits: Vec<ConfigEdit>,
}

/// Documentation facts about how a tool uses skills/plugins (from official docs).
#[derive(Debug, Clone, Serialize)]
pub struct UsageFacts {
    pub invocation: Vec<&'static str>,
    pub automatic: &'static str,
    pub restart: &'static str,
    pub sources: Vec<&'static str>,
}

/// A capability row for the Tools page.
#[derive(Debug, Clone, Serialize)]
pub struct Capability {
    pub kind: Kind,
    pub operation: &'static str,
    pub mechanism: Mechanism,
    pub note: &'static str,
}

/// Where the tool's own updates are published.
#[derive(Debug, Clone, Serialize)]
pub struct ToolUpdateSource {
    pub npm_package: Option<&'static str>,
    pub github_repo: Option<&'static str>,
    pub github_tag_prefix: &'static str,
    pub changelog_raw_url: Option<&'static str>,
    pub update_command: Option<&'static str>,
    pub docs_url: &'static str,
}

pub trait ToolAdapter: Send + Sync {
    fn id(&self) -> ToolId;

    /// Is the tool present, which version, which config dirs.
    fn detect(&self, ctx: &AdapterContext) -> ToolDetection;

    /// Finds every skill and plugin of this tool, globally and in `projects`.
    fn discover(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> DiscoveryResult;

    /// Paths worth watching for changes.
    fn watch_paths(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> Vec<PathBuf>;

    /// Static capability matrix (for the UI and docs).
    fn capabilities(&self) -> Vec<Capability>;

    /// Destination folder for a package of `format` named `name`.
    fn install_target(
        &self,
        ctx: &AdapterContext,
        format: Format,
        scope: Scope,
        project: Option<&Path>,
        name: &str,
        source_url: &str,
    ) -> Resolution<PathBuf>;

    /// Config edits that enable/disable an installation.
    fn toggle(&self, ctx: &AdapterContext, inst: &InstallationView, enable: bool) -> Resolution<Vec<ConfigEdit>>;

    /// What removing an installation entails.
    fn removal(&self, ctx: &AdapterContext, inst: &InstallationView) -> Resolution<RemovalSpec>;

    /// Can this tool load a package of `format` at all?
    fn supports_format(&self, format: Format) -> FormatSupport;

    /// How skills/plugins are used in this tool (official facts).
    fn usage(&self, kind: Kind) -> UsageFacts;

    fn update_source(&self) -> ToolUpdateSource;
}

/// Native support level of a package format in a tool.
#[derive(Debug, Clone, Serialize)]
pub struct FormatSupport {
    pub level: FormatLevel,
    pub note: &'static str,
    pub source: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatLevel {
    Native,
    ViaConversion,
    None,
}

pub type AdapterRef = Arc<dyn ToolAdapter>;

pub fn registry() -> Vec<AdapterRef> {
    vec![
        Arc::new(claude_code::ClaudeCodeAdapter),
        Arc::new(codex::CodexAdapter),
        Arc::new(opencode::OpenCodeAdapter),
        Arc::new(antigravity::AntigravityAdapter),
    ]
}

pub fn adapter_for(adapters: &[AdapterRef], tool: ToolId) -> Option<AdapterRef> {
    adapters.iter().find(|a| a.id() == tool).cloned()
}

/// Shared helper: info about a config directory.
pub fn dir_info(label: &str, path: PathBuf) -> ConfigDirInfo {
    let exists = path.is_dir();
    let writable = exists && crate::filesystem::is_writable_dir(&path);
    ConfigDirInfo { label: label.to_string(), path, exists, writable }
}

/// Tools that load packages placed directly under `path`'s parent folder,
/// according to each tool's documented search paths (docs/ADAPTERS.md).
/// Used to warn that one folder is shared by several tools.
pub fn loaders_of(home: &Path, path: &Path) -> Vec<crate::core::ToolId> {
    use crate::core::ToolId::*;
    let Some(parent) = path.parent() else { return vec![] };
    let global = |rel: &str| parent == home.join(rel);
    if global(".claude/skills") {
        return vec![ClaudeCode, OpenCode];
    }
    if global(".agents/skills") {
        return vec![Codex, OpenCode];
    }
    if global(".config/opencode/skills") || global(".config/opencode/plugins") {
        return vec![OpenCode];
    }
    if global(".gemini/config/skills") || global(".gemini/config/plugins") {
        return vec![Antigravity];
    }
    if global(".codex/skills") {
        return vec![Codex];
    }
    let ends = |rel: &str| parent.ends_with(rel);
    if ends(".claude/skills") {
        vec![ClaudeCode, OpenCode]
    } else if ends(".agents/skills") {
        vec![Codex, OpenCode, Antigravity]
    } else if ends(".opencode/skills") || ends(".opencode/plugins") {
        vec![OpenCode]
    } else if ends(".agents/plugins") || ends(".agent/skills") || ends(".agent/plugins") {
        vec![Antigravity]
    } else {
        vec![]
    }
}
