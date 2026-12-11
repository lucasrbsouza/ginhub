//! Antigravity adapter. Sources: the customization guides bundled with the
//! Antigravity CLI (see docs/ADAPTERS.md#antigravity).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::common::{self, read_json_file};
use super::{
    AdapterContext, Capability, DiscoveredInstallation, DiscoveryProblem, DiscoveryResult, FormatLevel, FormatSupport, InstallationView,
    ProjectRef, RemovalSpec, Resolution, ToolAdapter, ToolDetection, ToolUpdateSource, UsageFacts, dir_info,
};
use crate::core::{Format, InstallStatus, Kind, Mechanism, Origin, Scope, ToolId};
use crate::filesystem::config_edit::ConfigEdit;

pub struct AntigravityAdapter;

const DOCS: &str = "Antigravity CLI bundled guide: builtin/skills/agy-customizations";
const DOCS_PLUGIN: &str = "Antigravity CLI bundled guide: builtin/skills/plugin";
/// Workspace customization folder names, in the order the docs list them.
const WORKSPACE_DIRS: &[&str] = &[".agents", ".agent", "_agents", "_agent"];
/// Linux installation path of the IDE's product.json (mounted read-only when available).
pub const LINUX_PRODUCT_JSON: &str = "/usr/share/antigravity/resources/app/product.json";

fn global_dir(ctx: &AdapterContext) -> PathBuf {
    ctx.home.join(".gemini/config")
}

fn builtin_dir(ctx: &AdapterContext) -> PathBuf {
    ctx.home.join(".gemini/antigravity-cli/builtin")
}

fn plugin_manifest(dir: &Path) -> Option<(PathBuf, Option<Value>)> {
    for candidate in ["plugin.json", ".antigravity-plugin/plugin.json", ".gemini-plugin/plugin.json"] {
        let p = dir.join(candidate);
        if p.is_file() {
            return Some((p.clone(), read_json_file(&p).ok().flatten()));
        }
    }
    None
}

fn enabled_map(ctx: &AdapterContext, problems: &mut Vec<DiscoveryProblem>) -> Option<Value> {
    let path = global_dir(ctx).join("config.json");
    match read_json_file(&path) {
        Ok(v) => v.and_then(|v| v.get("plugins").cloned()),
        Err(message) => {
            problems.push(DiscoveryProblem { tool: ToolId::Antigravity, file: path, message });
            None
        }
    }
}

fn skills_in(
    root: &Path,
    scope: Scope,
    project: Option<&Path>,
    label: &str,
    origin: Origin,
    read_only: bool,
    out: &mut Vec<DiscoveredInstallation>,
) {
    for loc in common::scan_skill_dirs(root) {
        out.push(common::skill_installation(ToolId::Antigravity, scope, project, &loc, origin, read_only, label));
    }
}

#[allow(clippy::too_many_arguments)]
fn plugins_in(
    root: &Path,
    scope: Scope,
    project: Option<&Path>,
    label: &str,
    origin: Origin,
    read_only: bool,
    enabled: Option<&Value>,
    problems: &mut Vec<DiscoveryProblem>,
    out: &mut Vec<DiscoveredInstallation>,
) {
    let Ok(entries) = fs::read_dir(root) else { return };
    let mut entries: Vec<_> = entries.flatten().filter(|e| e.path().is_dir()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let dir = e.path();
        let dir_name = e.file_name().to_string_lossy().into_owned();
        if dir_name.starts_with('.') {
            continue;
        }
        let Some((manifest_path, manifest)) = plugin_manifest(&dir) else { continue };
        if manifest.is_none() {
            problems.push(DiscoveryProblem {
                tool: ToolId::Antigravity,
                file: manifest_path.clone(),
                message: "plugin.json does not parse".into(),
            });
        }
        let m = manifest.unwrap_or(Value::Null);
        let mstr = |k: &str| m.get(k).and_then(common::value_to_string);
        let ships_disabled = m.get("disabled").and_then(Value::as_bool).unwrap_or(false);
        let user_choice = enabled.and_then(|e| e.get(&dir_name)).and_then(|v| v.get("enabled")).and_then(Value::as_bool);
        let active = user_choice.unwrap_or(!ships_disabled);
        let status_detail = match user_choice {
            Some(_) => Some("from ~/.gemini/config/config.json".to_string()),
            None if ships_disabled => Some("plugin.json ships it disabled".to_string()),
            None => None,
        };
        let repo = match m.get("repository") {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(o)) => o.get("url").and_then(Value::as_str).map(String::from),
            _ => None,
        };
        let (installed_at, conf, src) = common::estimate_installed_at(&dir);
        out.push(DiscoveredInstallation {
            tool: ToolId::Antigravity,
            kind: Kind::Plugin,
            scope,
            project_path: project.map(Path::to_path_buf),
            path: dir.clone(),
            tool_key: Some(dir_name.clone()),
            origin,
            format: Format::AntigravityPlugin,
            name: mstr("name").unwrap_or(dir_name.clone()),
            display_name: mstr("displayName"),
            description: mstr("description"),
            version: mstr("version"),
            version_source: mstr("version").map(|_| "plugin.json".into()),
            status: if active { InstallStatus::Active } else { InstallStatus::Disabled },
            status_detail,
            read_only,
            source: common::git_checkout_source(&dir),
            installed_at,
            installed_at_confidence: conf,
            installed_at_source: src,
            last_modified_at: common::last_modified(&dir),
            homepage: mstr("homepage").or(repo),
            license: None,
            metadata: json!({
                "location": label,
                "dir": dir_name,
                "components": common::plugin_components(&dir),
                "rules": dir.join("rules/AGENTS.md").is_file() || dir.join("rules/GEMINI.md").is_file(),
            }),
        });
    }
}

impl ToolAdapter for AntigravityAdapter {
    fn id(&self) -> ToolId {
        ToolId::Antigravity
    }

    fn detect(&self, ctx: &AdapterContext) -> ToolDetection {
        let probe = ctx.host_probe.as_ref();
        let ide = read_json_file(Path::new(LINUX_PRODUCT_JSON))
            .ok()
            .flatten()
            .and_then(|p| p.get("ideVersion").and_then(common::value_to_string))
            .map(|v| (v, format!("{LINUX_PRODUCT_JSON} (ideVersion)")));
        let version = ide
            .or_else(|| probe.and_then(|p| p.version("antigravity")))
            .or_else(|| probe.and_then(|p| p.version("agy")).map(|(v, s)| (v, format!("{s} — CLI"))));
        let (version, version_source) = version.map(|(v, s)| (Some(v), Some(s))).unwrap_or((None, None));
        let gemini = ctx.home.join(".gemini");
        ToolDetection {
            tool: ToolId::Antigravity,
            detected: global_dir(ctx).is_dir() || gemini.join("antigravity-cli").is_dir() || ctx.home.join(".antigravity").is_dir(),
            version,
            version_source,
            config_dirs: vec![
                dir_info("Global customizations", global_dir(ctx)),
                dir_info("Global skills", global_dir(ctx).join("skills")),
                dir_info("Global plugins", global_dir(ctx).join("plugins")),
                dir_info("Built-in (read-only)", builtin_dir(ctx)),
            ],
        }
    }

    fn discover(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> DiscoveryResult {
        let mut result = DiscoveryResult::default();
        let enabled = enabled_map(ctx, &mut result.problems);
        let g = global_dir(ctx);
        skills_in(&g.join("skills"), Scope::Global, None, "~/.gemini/config/skills", Origin::User, false, &mut result.installations);
        plugins_in(
            &g.join("plugins"),
            Scope::Global,
            None,
            "~/.gemini/config/plugins",
            Origin::User,
            false,
            enabled.as_ref(),
            &mut result.problems,
            &mut result.installations,
        );
        let b = builtin_dir(ctx);
        skills_in(&b.join("skills"), Scope::Global, None, "built-in (Antigravity CLI)", Origin::Bundled, true, &mut result.installations);
        plugins_in(
            &b.join("plugins"),
            Scope::Global,
            None,
            "built-in (Antigravity CLI)",
            Origin::Bundled,
            true,
            enabled.as_ref(),
            &mut result.problems,
            &mut result.installations,
        );
        for p in projects {
            for dir in WORKSPACE_DIRS {
                let root = p.path.join(dir);
                if !root.is_dir() {
                    continue;
                }
                let label = format!("{dir}/");
                skills_in(
                    &root.join("skills"),
                    Scope::Local,
                    Some(&p.path),
                    &format!("{label}skills"),
                    Origin::User,
                    false,
                    &mut result.installations,
                );
                plugins_in(
                    &root.join("plugins"),
                    Scope::Local,
                    Some(&p.path),
                    &format!("{label}plugins"),
                    Origin::User,
                    false,
                    enabled.as_ref(),
                    &mut result.problems,
                    &mut result.installations,
                );
            }
        }
        result
    }

    fn watch_paths(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> Vec<PathBuf> {
        let g = global_dir(ctx);
        let mut paths = vec![g.join("skills"), g.join("plugins"), g.join("config.json")];
        for p in projects {
            for dir in WORKSPACE_DIRS {
                paths.push(p.path.join(dir));
            }
        }
        paths
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![
            Capability { kind: Kind::Skill, operation: "install", mechanism: Mechanism::Hub, note: "antigravity.skill.install" },
            Capability { kind: Kind::Skill, operation: "toggle", mechanism: Mechanism::Unsupported, note: "antigravity.skill.toggle" },
            Capability { kind: Kind::Skill, operation: "remove", mechanism: Mechanism::Hub, note: "antigravity.skill.remove" },
            Capability { kind: Kind::Skill, operation: "update", mechanism: Mechanism::Hub, note: "antigravity.skill.update" },
            Capability { kind: Kind::Plugin, operation: "install", mechanism: Mechanism::Hub, note: "antigravity.plugin.install" },
            Capability { kind: Kind::Plugin, operation: "toggle", mechanism: Mechanism::Command, note: "antigravity.plugin.toggle" },
            Capability { kind: Kind::Plugin, operation: "remove", mechanism: Mechanism::Hub, note: "antigravity.plugin.remove" },
            Capability { kind: Kind::Plugin, operation: "update", mechanism: Mechanism::Hub, note: "antigravity.plugin.update" },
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
            (Scope::Global, _) => global_dir(ctx),
            (Scope::Local, Some(p)) => p.join(".agents"),
            (Scope::Local, None) => return Resolution::Unsupported { reason: "a project is required for local installs".into() },
        };
        match format {
            Format::AgentSkill => Resolution::Hub(base.join("skills").join(name)),
            Format::AntigravityPlugin => Resolution::Hub(base.join("plugins").join(name)),
            Format::ClaudePlugin => Resolution::Command {
                commands: vec!["agy plugin import claude".into()],
                reason: "Antigravity can import Claude Code plugins that are already installed in Claude Code (`agy plugin import`)."
                    .into(),
            },
            _ => Resolution::Unsupported { reason: format!("Antigravity does not load {format} packages") },
        }
    }

    fn toggle(&self, _ctx: &AdapterContext, inst: &InstallationView, enable: bool) -> Resolution<Vec<ConfigEdit>> {
        match inst.kind {
            Kind::Plugin => {
                let dir = inst.tool_key.clone().unwrap_or_else(|| inst.name.clone());
                Resolution::Command {
                    commands: vec![format!("agy plugin {} {dir}", if enable { "enable" } else { "disable" })],
                    reason: "Antigravity stores this switch in ~/.gemini/config/config.json, which its language server writes atomically together with permission grants. Use the CLI (or the Customizations page) so the running app picks it up.".into(),
                }
            }
            Kind::Skill => Resolution::Unsupported {
                reason: "Antigravity has no documented per-skill switch. Remove the skill or package it in a plugin you can disable."
                    .into(),
            },
        }
    }

    fn removal(&self, _ctx: &AdapterContext, inst: &InstallationView) -> Resolution<RemovalSpec> {
        if inst.origin == Origin::Bundled {
            return Resolution::Unsupported {
                reason: "Built-in customizations ship with Antigravity and cannot be uninstalled; disable built-in plugins instead.".into(),
            };
        }
        Resolution::Hub(RemovalSpec { paths: vec![inst.path.clone()], config_edits: vec![] })
    }

    fn supports_format(&self, format: Format) -> FormatSupport {
        match format {
            Format::AgentSkill => FormatSupport { level: FormatLevel::Native, note: "skills/<name>/SKILL.md", source: DOCS },
            Format::AntigravityPlugin => {
                FormatSupport { level: FormatLevel::Native, note: "plugins/<name>/plugin.json", source: DOCS_PLUGIN }
            }
            Format::ClaudePlugin => FormatSupport {
                level: FormatLevel::ViaConversion,
                note: "`agy plugin install` stages Claude Code plugins (.claude-plugin/plugin.json); hooks are converted",
                source: DOCS_PLUGIN,
            },
            Format::CodexPlugin => FormatSupport {
                level: FormatLevel::ViaConversion,
                note: "only the skills bundled inside can be installed individually",
                source: DOCS,
            },
            Format::OpenCodePlugin => FormatSupport {
                level: FormatLevel::None,
                note: "OpenCode plugins are JavaScript modules for OpenCode's runtime",
                source: DOCS,
            },
        }
    }

    fn usage(&self, kind: Kind) -> UsageFacts {
        match kind {
            Kind::Skill => UsageFacts {
                invocation: vec!["activated by the agent when the description matches (progressive disclosure)"],
                automatic: "Yes: only name and description are loaded until the agent activates the skill.",
                restart: "Skills are available from the agent's next turn.",
                sources: vec![DOCS],
            },
            Kind::Plugin => UsageFacts {
                invocation: vec!["everything inside (skills, rules, hooks, MCP servers) is active while the plugin is enabled"],
                automatic: "Yes: rules in rules/AGENTS.md are always on while the plugin is enabled.",
                restart: "Plugins load by themselves; skills are available from the agent's next turn.",
                sources: vec![DOCS_PLUGIN],
            },
        }
    }

    fn update_source(&self) -> ToolUpdateSource {
        ToolUpdateSource {
            npm_package: None,
            github_repo: None,
            github_tag_prefix: "",
            changelog_raw_url: None,
            update_command: Some("agy update (CLI) · system package manager or in-app updater (IDE)"),
            docs_url: "https://antigravity.google",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_plugins_with_enabled_state() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let g = home.join(".gemini/config");
        fs::create_dir_all(g.join("plugins/cave/skills/c1")).unwrap();
        fs::write(g.join("plugins/cave/plugin.json"), "{ // jsonc\n \"name\": \"cave\", \"description\": \"x\", }").unwrap();
        fs::create_dir_all(g.join("skills/s1")).unwrap();
        fs::write(g.join("skills/s1/SKILL.md"), "---\nname: s1\ndescription: d\n---\n").unwrap();
        fs::write(g.join("config.json"), r#"{"plugins":{"cave":{"enabled":false}}}"#).unwrap();
        let ctx = AdapterContext { home: home.to_path_buf(), host_probe: None };
        let r = AntigravityAdapter.discover(&ctx, &[]);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        let cave = r.installations.iter().find(|i| i.name == "cave").unwrap();
        assert_eq!(cave.status, InstallStatus::Disabled);
        assert!(r.installations.iter().any(|i| i.name == "s1"));
    }

    #[test]
    fn plugin_toggle_is_a_command() {
        let inst = InstallationView {
            tool: ToolId::Antigravity,
            kind: Kind::Plugin,
            scope: Scope::Global,
            project_path: None,
            path: "/x".into(),
            tool_key: Some("cave".into()),
            origin: Origin::User,
            format: Format::AntigravityPlugin,
            name: "cave".into(),
            read_only: false,
            metadata: Value::Null,
        };
        let ctx = AdapterContext { home: "/h".into(), host_probe: None };
        match AntigravityAdapter.toggle(&ctx, &inst, false) {
            Resolution::Command { commands, .. } => assert_eq!(commands[0], "agy plugin disable cave"),
            other => panic!("unexpected {other:?}"),
        }
    }
}
