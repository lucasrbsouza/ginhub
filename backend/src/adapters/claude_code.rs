//! Claude Code adapter. Sources and rationale: docs/ADAPTERS.md#claude-code.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::common::{self, read_json_file};
use super::{
    AdapterContext, Capability, DiscoveredInstallation, DiscoveryProblem, DiscoveryResult, FormatLevel, FormatSupport, InstallationView,
    ProjectRef, RemovalSpec, Resolution, SourceInfo, ToolAdapter, ToolDetection, ToolUpdateSource, UsageFacts, dir_info,
};
use crate::core::time::parse as parse_time;
use crate::core::{DateConfidence, Format, InstallStatus, Kind, Mechanism, Origin, RefKind, Scope, ToolId};
use crate::filesystem::config_edit::{ConfigEdit, EditKind};

pub struct ClaudeCodeAdapter;

const DOCS_SKILLS: &str = "https://code.claude.com/docs/en/skills";
const DOCS_PLUGINS: &str = "https://code.claude.com/docs/en/plugins-reference";
const DOCS_LOADING: &str = "https://code.claude.com/docs/en/plugins/loading";

fn claude_dir(ctx: &AdapterContext) -> PathBuf {
    ctx.home.join(".claude")
}

fn user_settings(ctx: &AdapterContext) -> PathBuf {
    claude_dir(ctx).join("settings.json")
}

fn project_settings(project: &Path) -> PathBuf {
    project.join(".claude/settings.json")
}

fn local_settings(project: &Path) -> PathBuf {
    project.join(".claude/settings.local.json")
}

/// Settings files loaded once per discovery pass.
struct SettingsSet {
    user: Option<Value>,
    project: HashMap<PathBuf, (Option<Value>, Option<Value>)>,
}

impl SettingsSet {
    fn layers(&self, project: Option<&Path>) -> Vec<&Value> {
        // Highest precedence first: local, project, user.
        let mut out = Vec::new();
        if let Some(p) = project
            && let Some((proj, local)) = self.project.get(p)
        {
            if let Some(l) = local {
                out.push(l);
            }
            if let Some(pr) = proj {
                out.push(pr);
            }
        }
        if let Some(u) = &self.user {
            out.push(u);
        }
        out
    }

    fn skill_override(&self, project: Option<&Path>, name: &str) -> Option<String> {
        self.layers(project)
            .into_iter()
            .find_map(|v| v.get("skillOverrides").and_then(|o| o.get(name)).and_then(Value::as_str).map(String::from))
    }

    fn plugin_enabled(&self, project: Option<&Path>, key: &str) -> Option<bool> {
        self.layers(project).into_iter().find_map(|v| v.get("enabledPlugins").and_then(|o| o.get(key)).and_then(Value::as_bool))
    }
}

fn load_settings(ctx: &AdapterContext, projects: &[ProjectRef], problems: &mut Vec<DiscoveryProblem>) -> SettingsSet {
    let mut read = |path: PathBuf| match read_json_file(&path) {
        Ok(v) => v,
        Err(message) => {
            problems.push(DiscoveryProblem { tool: ToolId::ClaudeCode, file: path, message });
            None
        }
    };
    let user = read(user_settings(ctx));
    let mut project = HashMap::new();
    for p in projects {
        let proj = read(project_settings(&p.path));
        let local = read(local_settings(&p.path));
        project.insert(p.path.clone(), (proj, local));
    }
    SettingsSet { user, project }
}

fn apply_skill_status(inst: &mut DiscoveredInstallation, settings: &SettingsSet) {
    if inst.status == InstallStatus::Problem {
        return;
    }
    match settings.skill_override(inst.project_path.as_deref(), &inst.name).as_deref() {
        Some("off") => {
            inst.status = InstallStatus::Disabled;
            inst.status_detail = Some("skillOverrides = \"off\"".into());
        }
        Some(other @ ("name-only" | "user-invocable-only")) => {
            inst.status_detail = Some(format!("skillOverrides = \"{other}\""));
        }
        _ => {}
    }
}

fn read_manifest(dir: &Path) -> Option<Value> {
    read_json_file(&dir.join(".claude-plugin/plugin.json")).ok().flatten()
}

fn manifest_str(m: &Value, key: &str) -> Option<String> {
    m.get(key).and_then(common::value_to_string)
}

fn manifest_repo(m: &Value) -> Option<String> {
    match m.get("repository") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Object(o)) => o.get("url").and_then(Value::as_str).map(String::from),
        _ => None,
    }
}

fn skills_dir_plugins(root: &Path, scope: Scope, project: Option<&Path>, settings: &SettingsSet, out: &mut Vec<DiscoveredInstallation>) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let dir = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "synced" || !dir.join(".claude-plugin/plugin.json").is_file() {
            continue;
        }
        let manifest = read_manifest(&dir).unwrap_or(Value::Null);
        let plugin_name = manifest_str(&manifest, "name").unwrap_or(name.clone());
        let key = format!("{plugin_name}@skills-dir");
        let default_enabled = manifest.get("defaultEnabled").and_then(Value::as_bool).unwrap_or(true);
        let enabled = settings.plugin_enabled(project, &key).unwrap_or(default_enabled);
        let (installed_at, conf, src) = common::estimate_installed_at(&dir);
        out.push(DiscoveredInstallation {
            tool: ToolId::ClaudeCode,
            kind: Kind::Plugin,
            scope,
            project_path: project.map(Path::to_path_buf),
            path: dir.clone(),
            tool_key: Some(key),
            origin: Origin::SkillsDir,
            format: Format::ClaudePlugin,
            name: plugin_name,
            display_name: manifest_str(&manifest, "displayName"),
            description: manifest_str(&manifest, "description"),
            version: manifest_str(&manifest, "version"),
            version_source: manifest_str(&manifest, "version").map(|_| ".claude-plugin/plugin.json".into()),
            status: if enabled { InstallStatus::Active } else { InstallStatus::Disabled },
            status_detail: None,
            read_only: false,
            source: common::git_checkout_source(&dir),
            installed_at,
            installed_at_confidence: conf,
            installed_at_source: src,
            last_modified_at: common::last_modified(&dir),
            homepage: manifest_str(&manifest, "homepage").or_else(|| manifest_repo(&manifest)),
            license: manifest_str(&manifest, "license"),
            metadata: json!({ "location": "skills-dir plugin", "components": common::plugin_components(&dir) }),
        });
    }
}

fn skills_in(
    root: &Path,
    scope: Scope,
    project: Option<&Path>,
    label: &str,
    settings: &SettingsSet,
    out: &mut Vec<DiscoveredInstallation>,
) {
    for loc in common::scan_skill_dirs(root) {
        if loc.dir_name == "synced" || loc.path.join(".claude-plugin/plugin.json").is_file() {
            continue;
        }
        let mut inst = common::skill_installation(ToolId::ClaudeCode, scope, project, &loc, Origin::User, false, label);
        apply_skill_status(&mut inst, settings);
        out.push(inst);
    }
}

/// Marketplace metadata: source URL and per-plugin entries.
struct Marketplace {
    url: Option<String>,
    entries: HashMap<String, Value>,
}

fn load_marketplaces(ctx: &AdapterContext, problems: &mut Vec<DiscoveryProblem>) -> HashMap<String, Marketplace> {
    let path = claude_dir(ctx).join("plugins/known_marketplaces.json");
    let known = match read_json_file(&path) {
        Ok(Some(v)) => v,
        Ok(None) => return HashMap::new(),
        Err(message) => {
            problems.push(DiscoveryProblem { tool: ToolId::ClaudeCode, file: path, message });
            return HashMap::new();
        }
    };
    let mut out = HashMap::new();
    if let Some(obj) = known.as_object() {
        for (name, info) in obj {
            let source = info.get("source");
            let url = match source.and_then(|s| s.get("source")).and_then(Value::as_str) {
                Some("github") => source.and_then(|s| s.get("repo")).and_then(Value::as_str).map(common::github_url),
                Some("git" | "url") => source.and_then(|s| s.get("url")).and_then(Value::as_str).map(String::from),
                _ => None,
            };
            let mut entries = HashMap::new();
            if let Some(loc) = info.get("installLocation").and_then(Value::as_str)
                && let Ok(Some(m)) = read_json_file(&Path::new(loc).join(".claude-plugin/marketplace.json"))
                && let Some(plugins) = m.get("plugins").and_then(Value::as_array)
            {
                for p in plugins {
                    if let Some(n) = p.get("name").and_then(Value::as_str) {
                        entries.insert(n.to_string(), p.clone());
                    }
                }
            }
            out.insert(name.clone(), Marketplace { url, entries });
        }
    }
    out
}

/// Resolves a plugin's source repo/subpath from its marketplace entry.
fn plugin_source(market: Option<&Marketplace>, plugin: &str, commit: Option<String>) -> Option<SourceInfo> {
    let market = market?;
    let entry = market.entries.get(plugin);
    let evidence = "installed_plugins.json + known_marketplaces.json + marketplace.json".to_string();
    match entry.and_then(|e| e.get("source")) {
        Some(Value::String(rel)) => Some(SourceInfo {
            url: market.url.clone()?,
            ref_name: None,
            ref_kind: None,
            commit,
            subpath: Some(rel.trim_start_matches("./").trim_end_matches('/').to_string()).filter(|s| !s.is_empty()),
            evidence,
            tree_hash: None,
        }),
        Some(Value::Object(o)) => {
            let kind = o.get("source").and_then(Value::as_str).unwrap_or("");
            let url = match kind {
                "github" => o.get("repo").and_then(Value::as_str).map(common::github_url),
                "url" | "git" | "git-subdir" => {
                    o.get("url").and_then(Value::as_str).map(|u| if u.contains("://") { u.to_string() } else { common::github_url(u) })
                }
                _ => None,
            }?;
            // A marketplace can pin the plugin to one commit (`sha`): Claude
            // Code installs that commit, not the repository's newest one.
            let pin = o
                .get("sha")
                .and_then(Value::as_str)
                .filter(|s| s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit()))
                .map(str::to_lowercase);
            Some(SourceInfo {
                url,
                ref_name: pin.clone().or_else(|| o.get("ref").and_then(Value::as_str).map(String::from)),
                ref_kind: pin.as_ref().map(|_| RefKind::Marketplace),
                // The commit actually installed; the pin only for records
                // older than `gitCommitSha`.
                commit: commit.or(pin),
                subpath: o.get("path").and_then(Value::as_str).map(String::from),
                evidence,
                tree_hash: None,
            })
        }
        _ => market.url.clone().map(|url| SourceInfo {
            url,
            ref_name: None,
            ref_kind: None,
            commit,
            subpath: None,
            evidence,
            tree_hash: None,
        }),
    }
}

fn marketplace_plugins(
    ctx: &AdapterContext,
    projects: &[ProjectRef],
    settings: &SettingsSet,
    problems: &mut Vec<DiscoveryProblem>,
    out: &mut Vec<DiscoveredInstallation>,
) {
    let path = claude_dir(ctx).join("plugins/installed_plugins.json");
    let registry = match read_json_file(&path) {
        Ok(Some(v)) => v,
        Ok(None) => return,
        Err(message) => {
            problems.push(DiscoveryProblem { tool: ToolId::ClaudeCode, file: path, message });
            return;
        }
    };
    let markets = load_marketplaces(ctx, problems);
    let Some(plugins) = registry.get("plugins").and_then(Value::as_object) else { return };
    for (key, installs) in plugins {
        let (plugin_name, market_name) = key.split_once('@').unwrap_or((key.as_str(), ""));
        for install in installs.as_array().into_iter().flatten() {
            let scope_raw = install.get("scope").and_then(Value::as_str).unwrap_or("user");
            let project_path = install.get("projectPath").and_then(Value::as_str).map(PathBuf::from);
            let scope = if scope_raw == "user" { Scope::Global } else { Scope::Local };
            // Local/project installs are only reported for projects the user authorized.
            if scope == Scope::Local {
                let Some(pp) = &project_path else { continue };
                if !projects.iter().any(|p| &p.path == pp) {
                    continue;
                }
            }
            let install_path = install.get("installPath").and_then(Value::as_str).map(PathBuf::from).unwrap_or_default();
            let manifest = read_manifest(&install_path);
            let exists = install_path.is_dir();
            let market = markets.get(market_name);
            let entry = market.and_then(|m| m.entries.get(plugin_name));
            let enabled = settings.plugin_enabled(project_path.as_deref().filter(|_| scope == Scope::Local), key);
            let (status, detail) = if !exists {
                (InstallStatus::Problem, Some(format!("installPath does not exist: {}", install_path.display())))
            } else {
                match enabled {
                    Some(true) => (InstallStatus::Active, None),
                    Some(false) => (InstallStatus::Disabled, None),
                    None => {
                        let default = manifest.as_ref().and_then(|m| m.get("defaultEnabled")).and_then(Value::as_bool);
                        match default {
                            Some(false) => (InstallStatus::Disabled, Some("no enabledPlugins entry; manifest defaultEnabled=false".into())),
                            _ => (InstallStatus::Active, Some("no enabledPlugins entry; enabled by default".into())),
                        }
                    }
                }
            };
            let version = install.get("version").and_then(Value::as_str).filter(|v| *v != "unknown").map(String::from);
            let commit = install.get("gitCommitSha").and_then(Value::as_str).map(String::from);
            let installed_at = install.get("installedAt").and_then(Value::as_str).and_then(parse_time);
            let desc = manifest
                .as_ref()
                .and_then(|m| manifest_str(m, "description"))
                .or_else(|| entry.and_then(|e| e.get("description")).and_then(common::value_to_string));
            out.push(DiscoveredInstallation {
                tool: ToolId::ClaudeCode,
                kind: Kind::Plugin,
                scope,
                project_path: if scope == Scope::Local { project_path.clone() } else { None },
                path: install_path.clone(),
                tool_key: Some(key.clone()),
                origin: Origin::Marketplace,
                format: Format::ClaudePlugin,
                name: plugin_name.to_string(),
                display_name: manifest.as_ref().and_then(|m| manifest_str(m, "displayName")),
                description: desc,
                version: version.clone(),
                version_source: version.map(|_| "installed_plugins.json".into()),
                status,
                status_detail: detail,
                read_only: false,
                source: plugin_source(market, plugin_name, commit),
                installed_at,
                installed_at_confidence: if installed_at.is_some() { DateConfidence::Proven } else { DateConfidence::Unknown },
                installed_at_source: installed_at.map(|_| "installed_plugins.json (installedAt)".into()),
                last_modified_at: if exists { common::last_modified(&install_path) } else { None },
                homepage: manifest
                    .as_ref()
                    .and_then(|m| manifest_str(m, "homepage").or_else(|| manifest_repo(m)))
                    .or_else(|| entry.and_then(|e| e.get("homepage")).and_then(common::value_to_string)),
                license: manifest.as_ref().and_then(|m| manifest_str(m, "license")),
                metadata: json!({
                    "location": "plugin cache",
                    "marketplace": market_name,
                    "install_scope": scope_raw,
                    "last_updated": install.get("lastUpdated"),
                    "components": if exists { common::plugin_components(&install_path) } else { Value::Null },
                }),
            });
        }
    }
}

impl ToolAdapter for ClaudeCodeAdapter {
    fn id(&self) -> ToolId {
        ToolId::ClaudeCode
    }

    fn detect(&self, ctx: &AdapterContext) -> ToolDetection {
        let dir = claude_dir(ctx);
        let mut version = ctx.host_probe.as_ref().and_then(|p| p.version("claude"));
        if version.is_none() {
            // Native installer keeps one folder per version; the newest present
            // is a hint, not proof of the active one.
            let versions_dir = ctx.home.join(".local/share/claude/versions");
            if let Ok(entries) = fs::read_dir(&versions_dir) {
                let newest = entries.flatten().filter_map(|e| semver::Version::parse(&e.file_name().to_string_lossy()).ok()).max();
                version = newest.map(|v| (v.to_string(), "newest folder in ~/.local/share/claude/versions".into()));
            }
        }
        let (version, version_source) = version.map(|(v, s)| (Some(v), Some(s))).unwrap_or((None, None));
        ToolDetection {
            tool: ToolId::ClaudeCode,
            detected: dir.is_dir(),
            version,
            version_source,
            config_dirs: vec![
                dir_info("Claude Code config", dir.clone()),
                dir_info("Personal skills", dir.join("skills")),
                dir_info("Plugins", dir.join("plugins")),
            ],
        }
    }

    fn discover(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> DiscoveryResult {
        let mut result = DiscoveryResult::default();
        let settings = load_settings(ctx, projects, &mut result.problems);
        let skills_root = claude_dir(ctx).join("skills");
        skills_in(&skills_root, Scope::Global, None, "~/.claude/skills", &settings, &mut result.installations);
        skills_dir_plugins(&skills_root, Scope::Global, None, &settings, &mut result.installations);

        // Skills synced from claude.ai: listed, never modified.
        if let Ok(buckets) = fs::read_dir(skills_root.join("synced")) {
            for bucket in buckets.flatten().filter(|b| b.path().is_dir()) {
                for loc in common::scan_skill_dirs(&bucket.path()) {
                    let mut inst = common::skill_installation(
                        ToolId::ClaudeCode,
                        Scope::Global,
                        None,
                        &loc,
                        Origin::Synced,
                        true,
                        "~/.claude/skills/synced (claude.ai)",
                    );
                    apply_skill_status(&mut inst, &settings);
                    result.installations.push(inst);
                }
            }
        }

        for p in projects {
            let root = p.path.join(".claude/skills");
            skills_in(&root, Scope::Local, Some(&p.path), ".claude/skills", &settings, &mut result.installations);
            skills_dir_plugins(&root, Scope::Local, Some(&p.path), &settings, &mut result.installations);
        }
        marketplace_plugins(ctx, projects, &settings, &mut result.problems, &mut result.installations);
        result
    }

    fn watch_paths(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> Vec<PathBuf> {
        let dir = claude_dir(ctx);
        let mut paths = vec![
            dir.join("skills"),
            dir.join("settings.json"),
            dir.join("plugins/installed_plugins.json"),
            dir.join("plugins/known_marketplaces.json"),
        ];
        for p in projects {
            paths.push(p.path.join(".claude/skills"));
            paths.push(project_settings(&p.path));
            paths.push(local_settings(&p.path));
        }
        paths
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![
            Capability { kind: Kind::Skill, operation: "install", mechanism: Mechanism::Hub, note: "claude.skill.install" },
            Capability { kind: Kind::Skill, operation: "toggle", mechanism: Mechanism::Hub, note: "claude.skill.toggle" },
            Capability { kind: Kind::Skill, operation: "remove", mechanism: Mechanism::Hub, note: "claude.skill.remove" },
            Capability { kind: Kind::Skill, operation: "update", mechanism: Mechanism::Hub, note: "claude.skill.update" },
            Capability { kind: Kind::Plugin, operation: "install", mechanism: Mechanism::Hub, note: "claude.plugin.install" },
            Capability { kind: Kind::Plugin, operation: "toggle", mechanism: Mechanism::Hub, note: "claude.plugin.toggle" },
            Capability { kind: Kind::Plugin, operation: "remove", mechanism: Mechanism::Command, note: "claude.plugin.remove" },
            Capability { kind: Kind::Plugin, operation: "update", mechanism: Mechanism::Command, note: "claude.plugin.update" },
        ]
    }

    fn install_target(
        &self,
        ctx: &AdapterContext,
        format: Format,
        scope: Scope,
        project: Option<&Path>,
        name: &str,
        _source_url: &str,
    ) -> Resolution<PathBuf> {
        let base = match (scope, project) {
            (Scope::Global, _) => claude_dir(ctx).join("skills"),
            (Scope::Local, Some(p)) => p.join(".claude/skills"),
            (Scope::Local, None) => return Resolution::Unsupported { reason: "a project is required for local installs".into() },
        };
        match format {
            Format::AgentSkill | Format::ClaudePlugin => Resolution::Hub(base.join(name)),
            _ => Resolution::Unsupported { reason: format!("Claude Code does not load {format} packages") },
        }
    }

    fn toggle(&self, ctx: &AdapterContext, inst: &InstallationView, enable: bool) -> Resolution<Vec<ConfigEdit>> {
        let scoped_file = |global: PathBuf| match (&inst.scope, &inst.project_path) {
            (Scope::Local, Some(p)) => local_settings(p),
            _ => global,
        };
        match (inst.kind, inst.origin) {
            (Kind::Skill, _) => {
                let file = scoped_file(user_settings(ctx));
                Resolution::Hub(vec![ConfigEdit {
                    file,
                    description: format!("{} skill \"{}\" via skillOverrides", if enable { "Enable" } else { "Disable" }, inst.name),
                    kind: EditKind::JsonSet {
                        path: vec!["skillOverrides".into(), inst.name.clone()],
                        value: if enable { None } else { Some(Value::String("off".into())) },
                    },
                }])
            }
            (Kind::Plugin, Origin::Marketplace) => {
                let Some(key) = &inst.tool_key else {
                    return Resolution::Unsupported { reason: "plugin id unknown".into() };
                };
                let scope_raw = inst.metadata.get("install_scope").and_then(Value::as_str).unwrap_or("user");
                let file = match (scope_raw, &inst.project_path) {
                    ("project", Some(p)) => project_settings(p),
                    ("local", Some(p)) => local_settings(p),
                    _ => user_settings(ctx),
                };
                Resolution::Hub(vec![ConfigEdit {
                    file,
                    description: format!("Set enabledPlugins[\"{key}\"] = {enable}"),
                    kind: EditKind::JsonSet { path: vec!["enabledPlugins".into(), key.clone()], value: Some(Value::Bool(enable)) },
                }])
            }
            (Kind::Plugin, Origin::SkillsDir) => {
                let key = inst.tool_key.clone().unwrap_or_else(|| format!("{}@skills-dir", inst.name));
                let file = scoped_file(user_settings(ctx));
                Resolution::Hub(vec![ConfigEdit {
                    file,
                    description: format!("Set enabledPlugins[\"{key}\"] = {enable}"),
                    kind: EditKind::JsonSet { path: vec!["enabledPlugins".into(), key], value: Some(Value::Bool(enable)) },
                }])
            }
            _ => Resolution::Unsupported { reason: "no documented enable/disable mechanism for this item".into() },
        }
    }

    fn removal(&self, ctx: &AdapterContext, inst: &InstallationView) -> Resolution<RemovalSpec> {
        match inst.origin {
            Origin::Synced => Resolution::Unsupported {
                reason:
                    "Synced from your claude.ai account; it would be synced again. Manage it on claude.ai or hide it with skillOverrides."
                        .into(),
            },
            Origin::Marketplace => {
                let key = inst.tool_key.clone().unwrap_or_else(|| inst.name.clone());
                let scope_raw = inst.metadata.get("install_scope").and_then(Value::as_str).unwrap_or("user");
                let cmd = match &inst.project_path {
                    Some(p) if scope_raw != "user" => {
                        format!("cd {} && claude plugin uninstall {key} --scope {scope_raw}", shell_quote(p))
                    }
                    _ => format!("claude plugin uninstall {key} --scope user"),
                };
                Resolution::Command {
                    commands: vec![cmd],
                    reason:
                        "Marketplace plugins are registered in Claude Code's own plugin registry; uninstall them with the Claude Code CLI."
                            .into(),
                }
            }
            _ => {
                let mut edits = Vec::new();
                let settings_file = match (&inst.scope, &inst.project_path) {
                    (Scope::Local, Some(p)) => local_settings(p),
                    _ => user_settings(ctx),
                };
                if inst.kind == Kind::Skill {
                    edits.push(ConfigEdit {
                        file: settings_file,
                        description: format!("Remove skillOverrides[\"{}\"] if present", inst.name),
                        kind: EditKind::JsonSet { path: vec!["skillOverrides".into(), inst.name.clone()], value: None },
                    });
                } else if let Some(key) = &inst.tool_key {
                    edits.push(ConfigEdit {
                        file: settings_file,
                        description: format!("Remove enabledPlugins[\"{key}\"] if present"),
                        kind: EditKind::JsonSet { path: vec!["enabledPlugins".into(), key.clone()], value: None },
                    });
                }
                Resolution::Hub(RemovalSpec { paths: vec![inst.path.clone()], config_edits: edits })
            }
        }
    }

    fn supports_format(&self, format: Format) -> FormatSupport {
        match format {
            Format::AgentSkill => FormatSupport { level: FormatLevel::Native, note: "SKILL.md folders", source: DOCS_SKILLS },
            Format::ClaudePlugin => FormatSupport { level: FormatLevel::Native, note: ".claude-plugin/plugin.json", source: DOCS_PLUGINS },
            Format::AntigravityPlugin | Format::CodexPlugin => FormatSupport {
                level: FormatLevel::ViaConversion,
                note: "only the skills bundled inside can be installed individually",
                source: DOCS_SKILLS,
            },
            Format::OpenCodePlugin => FormatSupport {
                level: FormatLevel::None,
                note: "OpenCode plugins are JavaScript modules for OpenCode's runtime",
                source: DOCS_PLUGINS,
            },
        }
    }

    fn usage(&self, kind: Kind) -> UsageFacts {
        match kind {
            Kind::Skill => UsageFacts {
                invocation: vec!["/<skill-name>", "automatic, when the task matches the skill description"],
                automatic: "Yes, unless the skill sets `disable-model-invocation: true`.",
                restart: "Start a new session to make sure new or changed skills are loaded.",
                sources: vec![DOCS_SKILLS],
            },
            Kind::Plugin => UsageFacts {
                invocation: vec!["/<plugin-name>:<skill-name>", "plugin agents, hooks and MCP servers load while enabled"],
                automatic: "Plugin skills behave like skills; hooks run automatically while the plugin is enabled.",
                restart: "Run /reload-plugins or start a new session after installing, enabling or updating.",
                sources: vec![DOCS_PLUGINS, DOCS_LOADING],
            },
        }
    }

    fn update_source(&self) -> ToolUpdateSource {
        ToolUpdateSource {
            npm_package: Some("@anthropic-ai/claude-code"),
            github_repo: Some("anthropics/claude-code"),
            github_tag_prefix: "v",
            changelog_raw_url: Some("https://raw.githubusercontent.com/anthropics/claude-code/main/CHANGELOG.md"),
            update_command: Some("claude update"),
            docs_url: "https://code.claude.com/docs/en/setup",
        }
    }
}

pub(crate) fn shell_quote(p: &Path) -> String {
    let s = p.display().to_string();
    if s.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) { s } else { format!("'{}'", s.replace('\'', "'\\''")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(home: &Path) -> AdapterContext {
        AdapterContext { home: home.to_path_buf(), host_probe: None }
    }

    #[test]
    fn discovers_skills_plugins_and_status() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let skills = home.join(".claude/skills");
        fs::create_dir_all(skills.join("alpha")).unwrap();
        fs::write(skills.join("alpha/SKILL.md"), "---\nname: alpha\ndescription: A\n---\nbody").unwrap();
        fs::create_dir_all(skills.join("beta")).unwrap();
        fs::write(skills.join("beta/SKILL.md"), "---\nname: beta\ndescription: B\n---\n").unwrap();
        fs::create_dir_all(skills.join("synced/bucket/gamma")).unwrap();
        fs::write(skills.join("synced/bucket/gamma/SKILL.md"), "---\nname: gamma\ndescription: G\n---\n").unwrap();
        fs::write(home.join(".claude/settings.json"), r#"{"skillOverrides":{"beta":"off"},"enabledPlugins":{"p@m":false}}"#).unwrap();

        let cache = home.join(".claude/plugins/cache/m/p/1.0.0");
        fs::create_dir_all(cache.join(".claude-plugin")).unwrap();
        fs::write(cache.join(".claude-plugin/plugin.json"), r#"{"name":"p","version":"1.0.0","description":"Plug"}"#).unwrap();
        let registry = json!({"version":2,"plugins":{"p@m":[{"scope":"user","installPath":cache,"version":"1.0.0","installedAt":"2026-04-19T16:16:04.806Z","gitCommitSha":"abc"}]}});
        fs::write(home.join(".claude/plugins/installed_plugins.json"), registry.to_string()).unwrap();
        fs::write(
            home.join(".claude/plugins/known_marketplaces.json"),
            r#"{"m":{"source":{"source":"github","repo":"o/r"},"installLocation":"/nonexistent"}}"#,
        )
        .unwrap();

        let result = ClaudeCodeAdapter.discover(&ctx(home), &[]);
        assert!(result.problems.is_empty(), "{:?}", result.problems);
        let by_name = |n: &str| result.installations.iter().find(|i| i.name == n).unwrap();
        assert_eq!(by_name("alpha").status, InstallStatus::Active);
        assert_eq!(by_name("beta").status, InstallStatus::Disabled);
        assert!(by_name("gamma").read_only);
        assert_eq!(by_name("gamma").origin, Origin::Synced);
        let p = by_name("p");
        assert_eq!(p.status, InstallStatus::Disabled);
        assert_eq!(p.installed_at_confidence, DateConfidence::Proven);
        assert_eq!(p.source.as_ref().unwrap().url, "https://github.com/o/r");
        assert_eq!(p.source.as_ref().unwrap().commit.as_deref(), Some("abc"));
    }

    #[test]
    fn follows_the_commit_the_marketplace_pins() {
        let pin = "45bd1ae2c471cd861b8b6903f7dcab7c57aa0e59";
        let market = Marketplace {
            url: Some("https://github.com/o/market".into()),
            entries: HashMap::from([(
                "cr".to_string(),
                json!({"name":"cr","source":{"source":"url","url":"https://github.com/o/cr.git","sha":pin}}),
            )]),
        };
        let installed = "218590c03ecb1eee32e457870d90234656d591e4".to_string();
        let src = plugin_source(Some(&market), "cr", Some(installed.clone())).unwrap();
        assert_eq!(src.url, "https://github.com/o/cr.git");
        assert_eq!(src.ref_kind, Some(RefKind::Marketplace));
        assert_eq!(src.ref_name.as_deref(), Some(pin));
        assert_eq!(src.commit.as_deref(), Some(installed.as_str()));
        // Older records without gitCommitSha: the pin is what was installed.
        assert_eq!(plugin_source(Some(&market), "cr", None).unwrap().commit.as_deref(), Some(pin));
    }

    #[test]
    fn reports_invalid_settings() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join(".claude")).unwrap();
        fs::write(tmp.path().join(".claude/settings.json"), "{ broken").unwrap();
        let result = ClaudeCodeAdapter.discover(&ctx(tmp.path()), &[]);
        assert_eq!(result.problems.len(), 1);
    }

    #[test]
    fn marketplace_removal_is_a_command() {
        let inst = InstallationView {
            tool: ToolId::ClaudeCode,
            kind: Kind::Plugin,
            scope: Scope::Global,
            project_path: None,
            path: "/x".into(),
            tool_key: Some("p@m".into()),
            origin: Origin::Marketplace,
            format: Format::ClaudePlugin,
            name: "p".into(),
            read_only: false,
            metadata: json!({"install_scope":"user"}),
        };
        match ClaudeCodeAdapter.removal(&ctx(Path::new("/h")), &inst) {
            Resolution::Command { commands, .. } => assert_eq!(commands[0], "claude plugin uninstall p@m --scope user"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
