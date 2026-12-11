//! OpenAI Codex adapter. Sources and rationale: docs/ADAPTERS.md#openai-codex.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item};

use super::common::{self, read_json_file};
use super::{
    AdapterContext, Capability, DiscoveredInstallation, DiscoveryProblem, DiscoveryResult, FormatLevel, FormatSupport, InstallationView,
    ProjectRef, RemovalSpec, Resolution, SourceInfo, ToolAdapter, ToolDetection, ToolUpdateSource, UsageFacts, dir_info,
};
use crate::core::time::parse as parse_time;
use crate::core::{DateConfidence, Format, InstallStatus, Kind, Mechanism, Origin, RefKind, Scope, ToolId};
use crate::filesystem::config_edit::{ConfigEdit, EditKind};

pub struct CodexAdapter;

const DOCS_SKILLS: &str = "https://developers.openai.com/codex/skills";
const DOCS_PLUGINS: &str = "https://developers.openai.com/plugins/build/plugins";

fn codex_home(ctx: &AdapterContext) -> PathBuf {
    ctx.home.join(".codex")
}

fn config_path(ctx: &AdapterContext) -> PathBuf {
    codex_home(ctx).join("config.toml")
}

/// Entry of `~/.agents/.skill-lock.json` (written by the `skills` CLI).
#[derive(Debug, Clone)]
pub struct SkillLockEntry {
    pub source: SourceInfo,
    pub installed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub updated_at: Option<String>,
}

/// Reads `~/.agents/.skill-lock.json` if present.
pub fn read_skill_lock(home: &Path) -> std::collections::HashMap<String, SkillLockEntry> {
    let mut out = std::collections::HashMap::new();
    let Ok(Some(v)) = read_json_file(&home.join(".agents/.skill-lock.json")) else { return out };
    let Some(skills) = v.get("skills").and_then(Value::as_object) else { return out };
    for (name, s) in skills {
        let Some(url) = s.get("sourceUrl").and_then(Value::as_str) else { continue };
        let subpath = s.get("skillPath").and_then(Value::as_str).map(|p| p.trim_end_matches("SKILL.md").trim_end_matches('/').to_string());
        out.insert(
            name.clone(),
            SkillLockEntry {
                source: SourceInfo {
                    url: common::sanitize_url(url),
                    ref_name: None,
                    ref_kind: Some(RefKind::Default),
                    commit: None,
                    subpath,
                    evidence: "~/.agents/.skill-lock.json (skills CLI)".into(),
                    tree_hash: s.get("skillFolderHash").and_then(Value::as_str).map(String::from),
                },
                installed_at: s.get("installedAt").and_then(Value::as_str).and_then(parse_time),
                updated_at: s.get("updatedAt").and_then(Value::as_str).map(String::from),
            },
        );
    }
    out
}

/// Applies `.skill-lock.json` provenance to a skill found in `~/.agents/skills`.
pub fn apply_skill_lock(inst: &mut DiscoveredInstallation, lock: &std::collections::HashMap<String, SkillLockEntry>) {
    let key = inst.metadata.get("dir_name").and_then(Value::as_str).unwrap_or(&inst.name).to_string();
    if let Some(entry) = lock.get(&key) {
        inst.source = Some(entry.source.clone());
        inst.origin = Origin::ToolCli;
        if let Some(t) = entry.installed_at {
            inst.installed_at = Some(t);
            inst.installed_at_confidence = DateConfidence::Proven;
            inst.installed_at_source = Some("~/.agents/.skill-lock.json (installedAt)".into());
        }
        if let Some(obj) = inst.metadata.as_object_mut() {
            obj.insert("installed_by".into(), json!("skills CLI (~/.agents/.skill-lock.json)"));
            obj.insert("lock_updated_at".into(), json!(entry.updated_at));
        }
    }
}

struct CodexConfig {
    doc: Option<DocumentMut>,
}

impl CodexConfig {
    fn load(path: &Path, problems: &mut Vec<DiscoveryProblem>) -> Self {
        let doc = match fs::read_to_string(path) {
            Ok(text) => match text.parse::<DocumentMut>() {
                Ok(d) => Some(d),
                Err(e) => {
                    problems.push(DiscoveryProblem {
                        tool: ToolId::Codex,
                        file: path.to_path_buf(),
                        message: format!("invalid TOML: {e}"),
                    });
                    None
                }
            },
            Err(_) => None,
        };
        CodexConfig { doc }
    }

    /// `Some(false)` when the last matching `[[skills.config]]` entry disables it.
    fn skill_enabled(&self, skill_md: &Path, name: &str) -> Option<bool> {
        let arr = self.doc.as_ref()?.get("skills")?.get("config")?.as_array_of_tables()?;
        let path_str = skill_md.display().to_string();
        let mut result = None;
        for t in arr.iter() {
            let matches =
                t.get("path").and_then(Item::as_str) == Some(path_str.as_str()) || t.get("name").and_then(Item::as_str) == Some(name);
            if matches {
                result = t.get("enabled").and_then(Item::as_bool).or(result);
            }
        }
        result
    }

    fn plugins(&self) -> Vec<(String, Option<bool>)> {
        let Some(table) = self.doc.as_ref().and_then(|d| d.get("plugins")).and_then(Item::as_table) else {
            return vec![];
        };
        table.iter().filter(|(k, _)| *k != "_default").map(|(k, v)| (k.to_string(), v.get("enabled").and_then(Item::as_bool))).collect()
    }

    fn marketplace(&self, name: &str) -> Option<(String, String)> {
        let t = self.doc.as_ref()?.get("marketplaces")?.get(name)?;
        Some((t.get("source_type")?.as_str()?.to_string(), t.get("source")?.as_str()?.to_string()))
    }
}

fn skills_in(
    root: &Path,
    scope: Scope,
    project: Option<&Path>,
    label: &str,
    origin: Origin,
    read_only: bool,
    config: &CodexConfig,
    out: &mut Vec<DiscoveredInstallation>,
) -> Vec<usize> {
    let mut indexes = Vec::new();
    for loc in common::scan_skill_dirs(root) {
        let mut inst = common::skill_installation(ToolId::Codex, scope, project, &loc, origin, read_only, label);
        if inst.status != InstallStatus::Problem && config.skill_enabled(&loc.skill_file, &inst.name) == Some(false) {
            inst.status = InstallStatus::Disabled;
            inst.status_detail = Some("[[skills.config]] enabled = false".into());
        }
        indexes.push(out.len());
        out.push(inst);
    }
    indexes
}

fn read_plugin_manifest(dir: &Path) -> Option<Value> {
    for candidate in ["plugin.json", ".codex-plugin/plugin.json", ".claude-plugin/plugin.json"] {
        if let Ok(Some(v)) = read_json_file(&dir.join(candidate)) {
            return Some(v);
        }
    }
    None
}

fn pick_version_dir(plugin_dir: &Path) -> (Option<PathBuf>, Vec<String>) {
    let Ok(entries) = fs::read_dir(plugin_dir) else { return (None, vec![]) };
    let mut dirs: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path()))
        .collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.0));
    let names = dirs.iter().map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    (dirs.first().map(|(_, p)| p.clone()), names)
}

fn plugins(ctx: &AdapterContext, config: &CodexConfig, out: &mut Vec<DiscoveredInstallation>) {
    let cache = codex_home(ctx).join("plugins/cache");
    for (key, enabled) in config.plugins() {
        let Some((plugin, market)) = key.split_once('@') else { continue };
        let mut plugin_dir = cache.join(market).join(plugin);
        let mut remote = false;
        if !plugin_dir.is_dir() {
            let remote_dir = cache.join(format!("{market}-remote")).join(plugin);
            if remote_dir.is_dir() {
                plugin_dir = remote_dir;
                remote = true;
            }
        }
        let (version_dir, cached_versions) = pick_version_dir(&plugin_dir);
        let market_info = config.marketplace(market);
        let bundled = matches!(&market_info, Some((t, _)) if t == "local") || market.starts_with("openai-");
        let manifest = version_dir.as_deref().and_then(read_plugin_manifest);
        let install_meta = version_dir.as_deref().and_then(|d| read_json_file(&d.join(".codex-marketplace-install.json")).ok().flatten());
        let source = install_meta.as_ref().and_then(|m| {
            let url = m.get("source").and_then(Value::as_str)?;
            if m.get("source_type").and_then(Value::as_str) != Some("git") {
                return None;
            }
            Some(SourceInfo {
                url: common::sanitize_url(url),
                ref_name: m.get("ref_name").and_then(Value::as_str).map(String::from),
                ref_kind: Some(if m.get("ref_name").and_then(Value::as_str).is_some() { RefKind::Branch } else { RefKind::Default }),
                commit: m.get("revision").and_then(Value::as_str).map(String::from),
                subpath: None,
                evidence: ".codex-marketplace-install.json".into(),
                tree_hash: None,
            })
        });
        let (status, detail) = match (&version_dir, enabled) {
            (None, _) => (InstallStatus::Problem, Some("referenced in config.toml but not found in the plugin cache".to_string())),
            (Some(_), Some(true)) => (InstallStatus::Active, None),
            (Some(_), Some(false)) => (InstallStatus::Disabled, None),
            (Some(_), None) => (InstallStatus::Unknown, Some("no `enabled` key in config.toml".to_string())),
        };
        let path = version_dir.clone().unwrap_or_else(|| plugin_dir.clone());
        let (installed_at, conf, src) = common::estimate_installed_at(&path);
        let mstr = |k: &str| manifest.as_ref().and_then(|m| m.get(k)).and_then(common::value_to_string);
        let version = mstr("version")
            .or_else(|| version_dir.as_ref().map(|d| d.file_name().unwrap().to_string_lossy().into_owned()).filter(|v| v != "local"));
        out.push(DiscoveredInstallation {
            tool: ToolId::Codex,
            kind: Kind::Plugin,
            scope: Scope::Global,
            project_path: None,
            path: path.clone(),
            tool_key: Some(key.clone()),
            origin: if bundled { Origin::Bundled } else { Origin::Marketplace },
            format: Format::CodexPlugin,
            name: plugin.to_string(),
            display_name: manifest
                .as_ref()
                .and_then(|m| m.pointer("/interface/displayName").or_else(|| m.get("displayName")))
                .and_then(common::value_to_string),
            description: mstr("description"),
            version_source: version.as_ref().map(|_| "plugin manifest or cache folder name".into()),
            version,
            status,
            status_detail: detail,
            read_only: bundled,
            source,
            installed_at,
            installed_at_confidence: conf,
            installed_at_source: src,
            last_modified_at: if path.is_dir() { common::last_modified(&path) } else { None },
            homepage: mstr("homepage"),
            license: mstr("license"),
            metadata: json!({
                "location": "~/.codex/plugins/cache",
                "marketplace": market,
                "marketplace_source": market_info.map(|(t, s)| json!({"type": t, "source": s})),
                "cached_versions": cached_versions,
                "remote": remote,
                "components": version_dir.as_deref().map(common::plugin_components),
            }),
        });
    }
}

impl ToolAdapter for CodexAdapter {
    fn id(&self) -> ToolId {
        ToolId::Codex
    }

    fn detect(&self, ctx: &AdapterContext) -> ToolDetection {
        let home = codex_home(ctx);
        let (version, version_source) =
            ctx.host_probe.as_ref().and_then(|p| p.version("codex")).map(|(v, s)| (Some(v), Some(s))).unwrap_or((None, None));
        ToolDetection {
            tool: ToolId::Codex,
            detected: home.is_dir(),
            version,
            version_source,
            config_dirs: vec![
                dir_info("CODEX_HOME", home.clone()),
                dir_info("User skills", ctx.home.join(".agents/skills")),
                dir_info("Plugin cache", home.join("plugins/cache")),
            ],
        }
    }

    fn discover(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> DiscoveryResult {
        let mut result = DiscoveryResult::default();
        let config = CodexConfig::load(&config_path(ctx), &mut result.problems);
        let lock = read_skill_lock(&ctx.home);
        let user_idx = skills_in(
            &ctx.home.join(".agents/skills"),
            Scope::Global,
            None,
            "~/.agents/skills",
            Origin::User,
            false,
            &config,
            &mut result.installations,
        );
        for i in user_idx {
            apply_skill_lock(&mut result.installations[i], &lock);
        }
        skills_in(
            &codex_home(ctx).join("skills/.system"),
            Scope::Global,
            None,
            "~/.codex/skills/.system (bundled)",
            Origin::Bundled,
            true,
            &config,
            &mut result.installations,
        );
        // Older releases used $CODEX_HOME/skills; the current docs list ~/.agents/skills.
        let legacy = skills_in(
            &codex_home(ctx).join("skills"),
            Scope::Global,
            None,
            "~/.codex/skills (legacy location)",
            Origin::User,
            false,
            &config,
            &mut result.installations,
        );
        for i in legacy {
            let inst = &mut result.installations[i];
            if inst.status == InstallStatus::Active {
                inst.status = InstallStatus::Unknown;
                inst.status_detail = Some("legacy location ($CODEX_HOME/skills); current Codex docs list ~/.agents/skills".into());
            }
        }
        for p in projects {
            skills_in(
                &p.path.join(".agents/skills"),
                Scope::Local,
                Some(&p.path),
                ".agents/skills",
                Origin::User,
                false,
                &config,
                &mut result.installations,
            );
        }
        plugins(ctx, &config, &mut result.installations);
        result
    }

    fn watch_paths(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> Vec<PathBuf> {
        let mut paths = vec![
            ctx.home.join(".agents/skills"),
            ctx.home.join(".agents/.skill-lock.json"),
            config_path(ctx),
            codex_home(ctx).join("plugins/cache"),
        ];
        for p in projects {
            paths.push(p.path.join(".agents/skills"));
        }
        paths
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![
            Capability { kind: Kind::Skill, operation: "install", mechanism: Mechanism::Hub, note: "codex.skill.install" },
            Capability { kind: Kind::Skill, operation: "toggle", mechanism: Mechanism::Hub, note: "codex.skill.toggle" },
            Capability { kind: Kind::Skill, operation: "remove", mechanism: Mechanism::Hub, note: "codex.skill.remove" },
            Capability { kind: Kind::Skill, operation: "update", mechanism: Mechanism::Hub, note: "codex.skill.update" },
            Capability { kind: Kind::Plugin, operation: "install", mechanism: Mechanism::Command, note: "codex.plugin.install" },
            Capability { kind: Kind::Plugin, operation: "toggle", mechanism: Mechanism::Hub, note: "codex.plugin.toggle" },
            Capability { kind: Kind::Plugin, operation: "remove", mechanism: Mechanism::Command, note: "codex.plugin.remove" },
            Capability { kind: Kind::Plugin, operation: "update", mechanism: Mechanism::Command, note: "codex.plugin.update" },
        ]
    }

    fn install_target(
        &self,
        ctx: &AdapterContext,
        format: Format,
        scope: Scope,
        project: Option<&Path>,
        name: &str,
        source_url: &str,
    ) -> Resolution<PathBuf> {
        match format {
            Format::AgentSkill => match (scope, project) {
                (Scope::Global, _) => Resolution::Hub(ctx.home.join(".agents/skills").join(name)),
                (Scope::Local, Some(p)) => Resolution::Hub(p.join(".agents/skills").join(name)),
                (Scope::Local, None) => Resolution::Unsupported { reason: "a project is required for local installs".into() },
            },
            Format::CodexPlugin | Format::ClaudePlugin => Resolution::Command {
                commands: vec![
                    format!("codex plugin marketplace add {}", marketplace_arg(source_url)),
                    "codex plugin add <plugin>@<marketplace>".to_string(),
                ],
                reason: "Codex installs plugins from marketplaces (it also reads .claude-plugin/marketplace.json). Add the repository as a marketplace, then install the plugin.".into(),
            },
            _ => Resolution::Unsupported { reason: format!("Codex does not load {format} packages") },
        }
    }

    fn toggle(&self, ctx: &AdapterContext, inst: &InstallationView, enable: bool) -> Resolution<Vec<ConfigEdit>> {
        match inst.kind {
            Kind::Skill => {
                let skill_md = inst
                    .metadata
                    .get("skill_file")
                    .and_then(Value::as_str)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| inst.path.join("SKILL.md"));
                Resolution::Hub(vec![ConfigEdit {
                    file: config_path(ctx),
                    description: format!(
                        "{} skill \"{}\" with [[skills.config]] (restart Codex to apply)",
                        if enable { "Enable" } else { "Disable" },
                        inst.name
                    ),
                    kind: EditKind::TomlSkillEnabled { skill_md: skill_md.display().to_string(), name: inst.name.clone(), enabled: enable },
                }])
            }
            Kind::Plugin => {
                let Some(key) = &inst.tool_key else {
                    return Resolution::Unsupported { reason: "plugin id unknown".into() };
                };
                Resolution::Hub(vec![ConfigEdit {
                    file: config_path(ctx),
                    description: format!("Set [plugins.\"{key}\"] enabled = {enable}"),
                    kind: EditKind::TomlPluginEnabled { key: key.clone(), enabled: enable },
                }])
            }
        }
    }

    fn removal(&self, ctx: &AdapterContext, inst: &InstallationView) -> Resolution<RemovalSpec> {
        if inst.origin == Origin::Bundled {
            return Resolution::Unsupported { reason: "Bundled with Codex; it cannot be removed, only disabled.".into() };
        }
        match inst.kind {
            Kind::Skill => {
                let skill_md = inst.path.join("SKILL.md").display().to_string();
                Resolution::Hub(RemovalSpec {
                    paths: vec![inst.path.clone()],
                    config_edits: vec![ConfigEdit {
                        file: config_path(ctx),
                        description: "Remove [[skills.config]] entries pointing at this skill, if any".into(),
                        kind: EditKind::TomlRemoveSkillEntries { skill_md },
                    }],
                })
            }
            Kind::Plugin => Resolution::Command {
                commands: vec![format!("codex plugin remove {}", inst.tool_key.clone().unwrap_or_else(|| inst.name.clone()))],
                reason: "Codex manages its plugin cache and registry; uninstall with the Codex CLI.".into(),
            },
        }
    }

    fn supports_format(&self, format: Format) -> FormatSupport {
        match format {
            Format::AgentSkill => FormatSupport { level: FormatLevel::Native, note: "SKILL.md folders", source: DOCS_SKILLS },
            Format::CodexPlugin => FormatSupport { level: FormatLevel::Native, note: "plugin.json / .codex-plugin", source: DOCS_PLUGINS },
            Format::ClaudePlugin => FormatSupport {
                level: FormatLevel::ViaConversion,
                note: "Codex reads .claude-plugin/marketplace.json marketplaces (legacy-compatible); Claude-specific components may not apply",
                source: DOCS_PLUGINS,
            },
            Format::AntigravityPlugin => FormatSupport {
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
                invocation: vec!["$<skill-name> (explicit mention)", "implicit, when the task matches the skill description"],
                automatic: "Yes, unless agents/openai.yaml sets policy.allow_implicit_invocation: false (explicit $skill still works).",
                restart: "Restart Codex after changing skills or config.toml.",
                sources: vec![DOCS_SKILLS],
            },
            Kind::Plugin => UsageFacts {
                invocation: vec!["/plugins (browse and manage)", "bundled skills and MCP servers are available while enabled"],
                automatic: "Plugin skills follow the same rules as skills.",
                restart: "Restart Codex after enabling, disabling or updating plugins.",
                sources: vec![DOCS_PLUGINS],
            },
        }
    }

    fn update_source(&self) -> ToolUpdateSource {
        ToolUpdateSource {
            npm_package: Some("@openai/codex"),
            github_repo: Some("openai/codex"),
            github_tag_prefix: "rust-v",
            changelog_raw_url: None,
            update_command: Some("codex update"),
            docs_url: "https://developers.openai.com/codex/cli",
        }
    }
}

/// `owner/repo` for GitHub URLs, the URL itself otherwise.
fn marketplace_arg(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("https://github.com/") {
        return rest.trim_end_matches(".git").trim_end_matches('/').to_string();
    }
    url.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_skills_lock_and_plugins() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let skills = home.join(".agents/skills");
        fs::create_dir_all(skills.join("cave")).unwrap();
        fs::write(skills.join("cave/SKILL.md"), "---\nname: cave\ndescription: d\n---\n").unwrap();
        fs::create_dir_all(skills.join("off")).unwrap();
        fs::write(skills.join("off/SKILL.md"), "---\nname: off\ndescription: d\n---\n").unwrap();
        fs::write(
            home.join(".agents/.skill-lock.json"),
            r#"{"version":3,"skills":{"cave":{"sourceUrl":"https://github.com/o/r.git","skillPath":"skills/cave/SKILL.md","skillFolderHash":"abc","installedAt":"2026-05-18T13:26:37.927Z"}}}"#,
        )
        .unwrap();
        fs::create_dir_all(home.join(".codex")).unwrap();
        let off_md = skills.join("off/SKILL.md");
        fs::write(
            home.join(".codex/config.toml"),
            format!(
                "[plugins.\"p@m\"]\nenabled = false\n\n[marketplaces.m]\nsource_type = \"git\"\nsource = \"https://github.com/o/m.git\"\n\n[[skills.config]]\npath = \"{}\"\nenabled = false\n",
                off_md.display()
            ),
        )
        .unwrap();
        let vdir = home.join(".codex/plugins/cache/m/p/1.0.0/.codex-plugin");
        fs::create_dir_all(&vdir).unwrap();
        fs::write(vdir.join("plugin.json"), r#"{"name":"p","version":"1.0.0","description":"P"}"#).unwrap();
        fs::write(
            vdir.parent().unwrap().join(".codex-marketplace-install.json"),
            r#"{"source_type":"git","source":"https://github.com/o/m.git","ref_name":null,"revision":"deadbeef"}"#,
        )
        .unwrap();

        let ctx = AdapterContext { home: home.to_path_buf(), host_probe: None };
        let r = CodexAdapter.discover(&ctx, &[]);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        let get = |n: &str| r.installations.iter().find(|i| i.name == n).unwrap();
        let cave = get("cave");
        assert_eq!(cave.installed_at_confidence, DateConfidence::Proven);
        assert_eq!(cave.source.as_ref().unwrap().subpath.as_deref(), Some("skills/cave"));
        assert_eq!(get("off").status, InstallStatus::Disabled);
        let p = get("p");
        assert_eq!(p.status, InstallStatus::Disabled);
        assert_eq!(p.version.as_deref(), Some("1.0.0"));
        assert_eq!(p.source.as_ref().unwrap().commit.as_deref(), Some("deadbeef"));
    }

    #[test]
    fn plugin_install_is_a_command() {
        let ctx = AdapterContext { home: "/h".into(), host_probe: None };
        match CodexAdapter.install_target(&ctx, Format::CodexPlugin, Scope::Global, None, "p", "https://github.com/o/r") {
            Resolution::Command { commands, .. } => assert_eq!(commands[0], "codex plugin marketplace add o/r"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
