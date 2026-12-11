//! OpenCode adapter. Sources and rationale: docs/ADAPTERS.md#opencode.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::codex::{apply_skill_lock, read_skill_lock};
use super::common::{self, read_json_file};
use super::{
    AdapterContext, Capability, DiscoveredInstallation, DiscoveryProblem, DiscoveryResult, FormatLevel, FormatSupport, InstallationView,
    ProjectRef, RemovalSpec, Resolution, SourceInfo, ToolAdapter, ToolDetection, ToolUpdateSource, UsageFacts, dir_info,
};
use crate::core::{DateConfidence, Format, InstallStatus, Kind, Mechanism, Origin, RefKind, Scope, ToolId};
use crate::filesystem::config_edit::ConfigEdit;

pub struct OpenCodeAdapter;

const DOCS_SKILLS: &str = "https://opencode.ai/docs/skills";
const DOCS_PLUGINS: &str = "https://opencode.ai/docs/plugins";
const DOCS_PERMISSIONS: &str = "https://opencode.ai/docs/permissions";

fn config_dir(ctx: &AdapterContext) -> PathBuf {
    ctx.home.join(".config/opencode")
}

fn config_files(dir: &Path) -> Vec<PathBuf> {
    ["opencode.json", "opencode.jsonc"].iter().map(|f| dir.join(f)).filter(|p| p.is_file()).collect()
}

/// A loaded OpenCode config file.
struct OcConfig {
    path: PathBuf,
    value: Value,
}

fn load_configs(paths: Vec<PathBuf>, problems: &mut Vec<DiscoveryProblem>) -> Vec<OcConfig> {
    let mut out = Vec::new();
    for path in paths {
        match read_json_file(&path) {
            Ok(Some(value)) => out.push(OcConfig { path, value }),
            Ok(None) => {}
            Err(message) => problems.push(DiscoveryProblem { tool: ToolId::OpenCode, file: path, message }),
        }
    }
    out
}

fn has_skill_permission_rules(configs: &[OcConfig]) -> bool {
    configs.iter().any(|c| {
        c.value.pointer("/permission/skill").is_some()
            || c.value
                .get("permissions")
                .and_then(Value::as_array)
                .is_some_and(|rules| rules.iter().any(|r| r.get("action").and_then(Value::as_str) == Some("skill")))
    })
}

/// Skill roots in OpenCode precedence order (lowest first).
fn skill_roots(ctx: &AdapterContext, project: Option<&Path>) -> Vec<(PathBuf, &'static str)> {
    match project {
        None => vec![
            (ctx.home.join(".claude/skills"), "~/.claude/skills (Claude-compatible)"),
            (ctx.home.join(".agents/skills"), "~/.agents/skills (agent-compatible)"),
            (config_dir(ctx).join("skills"), "~/.config/opencode/skills"),
        ],
        Some(p) => vec![
            (p.join(".claude/skills"), ".claude/skills (Claude-compatible)"),
            (p.join(".agents/skills"), ".agents/skills (agent-compatible)"),
            (p.join(".opencode/skills"), ".opencode/skills"),
        ],
    }
}

fn discover_skills(ctx: &AdapterContext, project: Option<&ProjectRef>, permission_rules: bool, out: &mut Vec<DiscoveredInstallation>) {
    let scope = if project.is_some() { Scope::Local } else { Scope::Global };
    let project_path = project.map(|p| p.path.as_path());
    let lock = if project.is_none() { read_skill_lock(&ctx.home) } else { HashMap::new() };
    let start = out.len();
    for (root, label) in skill_roots(ctx, project_path) {
        for loc in common::scan_skill_tree(&root, 6, true) {
            let mut inst = common::skill_installation(ToolId::OpenCode, scope, project_path, &loc, Origin::User, false, label);
            // In OpenCode the skill ID is the path-derived name, not the frontmatter name.
            if let Some(obj) = inst.metadata.as_object_mut() {
                obj.insert("opencode_id".into(), json!(loc.dir_name));
            }
            if root.ends_with(".agents/skills") && project.is_none() {
                apply_skill_lock(&mut inst, &lock);
            }
            if root.ends_with(".claude/skills") && loc.path.components().any(|c| c.as_os_str() == "synced") {
                inst.read_only = true;
                inst.origin = Origin::Synced;
            }
            if inst.status == InstallStatus::Active && permission_rules {
                inst.status_detail = Some("skill permission rules exist in opencode.json; GinHub does not evaluate them".into());
            }
            out.push(inst);
        }
    }
    // Later (higher-precedence) entries win on duplicate IDs.
    let mut winner: HashMap<String, PathBuf> = HashMap::new();
    for inst in out[start..].iter() {
        let id = inst.metadata.get("opencode_id").and_then(Value::as_str).unwrap_or(&inst.name).to_string();
        winner.insert(id, inst.path.clone());
    }
    for inst in out[start..].iter_mut() {
        let id = inst.metadata.get("opencode_id").and_then(Value::as_str).unwrap_or(&inst.name).to_string();
        if let Some(w) = winner.get(&id)
            && w != &inst.path
        {
            inst.status_detail = Some(format!("shadowed by a higher-precedence skill with the same ID at {}", w.display()));
            if let Some(obj) = inst.metadata.as_object_mut() {
                obj.insert("shadowed_by".into(), json!(w));
            }
        }
    }
}

fn local_plugins(dir: &Path, scope: Scope, project: Option<&Path>, label: &str, out: &mut Vec<DiscoveredInstallation>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let path = e.path();
        let is_file_plugin = path.is_file() && (name.ends_with(".js") || name.ends_with(".ts") || name.ends_with(".mjs"));
        let is_pkg = path.is_dir();
        if !is_file_plugin && !is_pkg {
            continue;
        }
        let pkg = if is_pkg { read_json_file(&path.join("package.json")).ok().flatten() } else { None };
        let pstr = |k: &str| pkg.as_ref().and_then(|p| p.get(k)).and_then(common::value_to_string);
        let display = name.trim_end_matches(".js").trim_end_matches(".ts").trim_end_matches(".mjs").to_string();
        let (installed_at, conf, src) = common::estimate_installed_at(&path);
        out.push(DiscoveredInstallation {
            tool: ToolId::OpenCode,
            kind: Kind::Plugin,
            scope,
            project_path: project.map(Path::to_path_buf),
            path: path.clone(),
            tool_key: None,
            origin: Origin::User,
            format: Format::OpenCodePlugin,
            name: pstr("name").unwrap_or(display),
            display_name: None,
            description: pstr("description"),
            version: pstr("version"),
            version_source: pstr("version").map(|_| "package.json".into()),
            status: InstallStatus::Active,
            status_detail: Some("local plugins are loaded automatically at startup".into()),
            read_only: false,
            source: if is_pkg { common::git_checkout_source(&path) } else { None },
            installed_at,
            installed_at_confidence: conf,
            installed_at_source: src,
            last_modified_at: common::last_modified(&path),
            homepage: pstr("homepage"),
            license: pstr("license"),
            metadata: json!({ "location": label, "single_file": is_file_plugin }),
        });
    }
}

fn npm_plugins(configs: &[OcConfig], scope: Scope, project: Option<&Path>, out: &mut Vec<DiscoveredInstallation>) {
    for cfg in configs {
        let mut specs: Vec<String> = Vec::new();
        for key in ["plugin", "plugins"] {
            for entry in cfg.value.get(key).and_then(Value::as_array).into_iter().flatten() {
                match entry {
                    Value::String(s) => specs.push(s.clone()),
                    Value::Object(o) => {
                        if let Some(p) = o.get("package").and_then(Value::as_str) {
                            specs.push(p.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        let disabled: Vec<String> = specs.iter().filter_map(|s| s.strip_prefix('-').map(String::from)).collect();
        for spec in specs.iter().filter(|s| !s.starts_with('-') && *s != "*") {
            // Local path entries are handled as files; only npm-style specs here.
            if spec.starts_with('.') || spec.starts_with('/') || spec.starts_with("file:") || spec.starts_with('~') {
                continue;
            }
            let (pkg, version) = split_npm_spec(spec);
            let is_disabled = disabled.iter().any(|d| d == &pkg || d == spec);
            out.push(DiscoveredInstallation {
                tool: ToolId::OpenCode,
                kind: Kind::Plugin,
                scope,
                project_path: project.map(Path::to_path_buf),
                path: cfg.path.clone(),
                tool_key: Some(spec.clone()),
                origin: Origin::Marketplace,
                format: Format::OpenCodePlugin,
                name: pkg.clone(),
                display_name: None,
                description: None,
                version: version.clone(),
                version_source: version.as_ref().map(|_| "npm spec in opencode.json".into()),
                status: if is_disabled { InstallStatus::Disabled } else { InstallStatus::Active },
                status_detail: Some("npm plugin declared in config; installed by OpenCode at startup".into()),
                read_only: false,
                source: Some(SourceInfo {
                    url: format!("https://www.npmjs.com/package/{pkg}"),
                    ref_name: version.clone(),
                    ref_kind: Some(if version.is_some() { RefKind::Tag } else { RefKind::Default }),
                    commit: None,
                    subpath: None,
                    evidence: format!("npm spec in {}", cfg.path.display()),
                    tree_hash: None,
                }),
                installed_at: None,
                installed_at_confidence: DateConfidence::Unknown,
                installed_at_source: None,
                last_modified_at: None,
                homepage: Some(format!("https://www.npmjs.com/package/{pkg}")),
                license: None,
                metadata: json!({ "location": cfg.path, "npm_package": pkg, "registry": "npm" }),
            });
        }
    }
}

/// Splits `@scope/name@1.2.3` / `name@latest` into package and version.
pub fn split_npm_spec(spec: &str) -> (String, Option<String>) {
    let (body, scoped) = match spec.strip_prefix('@') {
        Some(rest) => (rest, true),
        None => (spec, false),
    };
    match body.rsplit_once('@') {
        Some((name, ver)) if !ver.is_empty() => {
            let pkg = if scoped { format!("@{name}") } else { name.to_string() };
            (pkg, Some(ver.to_string()))
        }
        _ => (spec.to_string(), None),
    }
}

impl ToolAdapter for OpenCodeAdapter {
    fn id(&self) -> ToolId {
        ToolId::OpenCode
    }

    fn detect(&self, ctx: &AdapterContext) -> ToolDetection {
        let dir = config_dir(ctx);
        let (version, version_source) =
            ctx.host_probe.as_ref().and_then(|p| p.version("opencode")).map(|(v, s)| (Some(v), Some(s))).unwrap_or((None, None));
        ToolDetection {
            tool: ToolId::OpenCode,
            detected: dir.is_dir() || ctx.home.join(".opencode").is_dir(),
            version,
            version_source,
            config_dirs: vec![
                dir_info("Global config", dir.clone()),
                dir_info("Global skills", dir.join("skills")),
                dir_info("Global plugins", dir.join("plugins")),
            ],
        }
    }

    fn discover(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> DiscoveryResult {
        let mut result = DiscoveryResult::default();
        let global_cfg = load_configs(config_files(&config_dir(ctx)), &mut result.problems);
        discover_skills(ctx, None, has_skill_permission_rules(&global_cfg), &mut result.installations);
        local_plugins(&config_dir(ctx).join("plugins"), Scope::Global, None, "~/.config/opencode/plugins", &mut result.installations);
        npm_plugins(&global_cfg, Scope::Global, None, &mut result.installations);
        for p in projects {
            let mut files = config_files(&p.path);
            files.extend(config_files(&p.path.join(".opencode")));
            let cfgs = load_configs(files, &mut result.problems);
            let rules = has_skill_permission_rules(&global_cfg) || has_skill_permission_rules(&cfgs);
            discover_skills(ctx, Some(p), rules, &mut result.installations);
            local_plugins(&p.path.join(".opencode/plugins"), Scope::Local, Some(&p.path), ".opencode/plugins", &mut result.installations);
            npm_plugins(&cfgs, Scope::Local, Some(&p.path), &mut result.installations);
        }
        result
    }

    fn watch_paths(&self, ctx: &AdapterContext, projects: &[ProjectRef]) -> Vec<PathBuf> {
        let dir = config_dir(ctx);
        let mut paths = vec![dir.join("skills"), dir.join("plugins"), dir.join("opencode.json"), dir.join("opencode.jsonc")];
        for p in projects {
            paths.push(p.path.join(".opencode"));
            paths.push(p.path.join("opencode.json"));
            paths.push(p.path.join("opencode.jsonc"));
        }
        paths
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![
            Capability { kind: Kind::Skill, operation: "install", mechanism: Mechanism::Hub, note: "opencode.skill.install" },
            Capability { kind: Kind::Skill, operation: "toggle", mechanism: Mechanism::Unsupported, note: "opencode.skill.toggle" },
            Capability { kind: Kind::Skill, operation: "remove", mechanism: Mechanism::Hub, note: "opencode.skill.remove" },
            Capability { kind: Kind::Skill, operation: "update", mechanism: Mechanism::Hub, note: "opencode.skill.update" },
            Capability { kind: Kind::Plugin, operation: "install", mechanism: Mechanism::Hub, note: "opencode.plugin.install" },
            Capability { kind: Kind::Plugin, operation: "toggle", mechanism: Mechanism::Unsupported, note: "opencode.plugin.toggle" },
            Capability { kind: Kind::Plugin, operation: "remove", mechanism: Mechanism::Hub, note: "opencode.plugin.remove" },
            Capability { kind: Kind::Plugin, operation: "update", mechanism: Mechanism::Hub, note: "opencode.plugin.update" },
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
            (Scope::Global, _) => config_dir(ctx),
            (Scope::Local, Some(p)) => p.join(".opencode"),
            (Scope::Local, None) => return Resolution::Unsupported { reason: "a project is required for local installs".into() },
        };
        match format {
            Format::AgentSkill => Resolution::Hub(base.join("skills").join(name)),
            Format::OpenCodePlugin => Resolution::Hub(base.join("plugins").join(name)),
            _ => Resolution::Unsupported { reason: format!("OpenCode does not load {format} packages") },
        }
    }

    fn toggle(&self, _ctx: &AdapterContext, inst: &InstallationView, _enable: bool) -> Resolution<Vec<ConfigEdit>> {
        let reason = match inst.kind {
            Kind::Skill => format!(
                "OpenCode hides skills through permission rules (action \"skill\", effect \"deny\"). The config schema accepts both the older `permission` object and the newer `permissions` array, so GinHub does not write it automatically. See {DOCS_PERMISSIONS}."
            ),
            Kind::Plugin => {
                "OpenCode has no documented per-plugin switch for local plugin files; remove the plugin or move it out of the plugins folder.".to_string()
            }
        };
        Resolution::Unsupported { reason }
    }

    fn removal(&self, _ctx: &AdapterContext, inst: &InstallationView) -> Resolution<RemovalSpec> {
        if inst.read_only {
            return Resolution::Unsupported { reason: "This entry is managed elsewhere (read-only).".into() };
        }
        if inst.kind == Kind::Plugin && inst.tool_key.is_some() {
            let spec = inst.tool_key.clone().unwrap_or_default();
            return Resolution::Command {
                commands: vec![format!("Edit {} and remove \"{spec}\" from the plugin list", inst.path.display())],
                reason: "npm plugins are declared in opencode.json; GinHub does not rewrite arrays in that file.".into(),
            };
        }
        Resolution::Hub(RemovalSpec { paths: vec![inst.path.clone()], config_edits: vec![] })
    }

    fn supports_format(&self, format: Format) -> FormatSupport {
        match format {
            Format::AgentSkill => FormatSupport {
                level: FormatLevel::Native,
                note: "SKILL.md folders (also reads .claude/skills and .agents/skills)",
                source: DOCS_SKILLS,
            },
            Format::OpenCodePlugin => FormatSupport { level: FormatLevel::Native, note: "JS/TS plugin modules", source: DOCS_PLUGINS },
            Format::ClaudePlugin | Format::CodexPlugin | Format::AntigravityPlugin => FormatSupport {
                level: FormatLevel::ViaConversion,
                note: "only the skills bundled inside can be installed individually",
                source: DOCS_SKILLS,
            },
        }
    }

    fn usage(&self, kind: Kind) -> UsageFacts {
        match kind {
            Kind::Skill => UsageFacts {
                invocation: vec!["@<skill-id> in the prompt", "the model loads it with the `skill` tool when relevant"],
                automatic: "Yes, unless `disable-model-invocation: true` or `metadata.opencode/autoinvoke: false`.",
                restart: "Start a new session after adding or changing skills.",
                sources: vec![DOCS_SKILLS],
            },
            Kind::Plugin => UsageFacts {
                invocation: vec!["plugins hook into OpenCode events automatically"],
                automatic: "Yes: local plugins are loaded at startup; they run code inside OpenCode.",
                restart: "Restart OpenCode after installing or changing plugins.",
                sources: vec![DOCS_PLUGINS],
            },
        }
    }

    fn update_source(&self) -> ToolUpdateSource {
        ToolUpdateSource {
            npm_package: Some("opencode-ai"),
            github_repo: Some("anomalyco/opencode"),
            github_tag_prefix: "v",
            changelog_raw_url: None,
            update_command: Some("opencode upgrade"),
            docs_url: "https://opencode.ai/docs",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_npm_specs() {
        assert_eq!(split_npm_spec("opencode-x"), ("opencode-x".into(), None));
        assert_eq!(split_npm_spec("opencode-x@1.2.0"), ("opencode-x".into(), Some("1.2.0".into())));
        assert_eq!(split_npm_spec("@acme/p@latest"), ("@acme/p".into(), Some("latest".into())));
        assert_eq!(split_npm_spec("@acme/p"), ("@acme/p".into(), None));
    }

    #[test]
    fn discovers_skills_with_precedence_and_plugins() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        for root in [".claude/skills/dup", ".config/opencode/skills/dup"] {
            fs::create_dir_all(home.join(root)).unwrap();
            fs::write(home.join(root).join("SKILL.md"), "---\nname: dup\ndescription: d\n---\n").unwrap();
        }
        fs::create_dir_all(home.join(".config/opencode/plugins")).unwrap();
        fs::write(home.join(".config/opencode/plugins/notify.ts"), "export default {}").unwrap();
        fs::write(home.join(".config/opencode/opencode.json"), r#"{"plugin":["opencode-wakatime@1.0.0"]}"#).unwrap();
        let ctx = AdapterContext { home: home.to_path_buf(), host_probe: None };
        let r = OpenCodeAdapter.discover(&ctx, &[]);
        let dups: Vec<_> = r.installations.iter().filter(|i| i.name == "dup").collect();
        assert_eq!(dups.len(), 2);
        let shadowed = dups.iter().find(|i| i.path.starts_with(home.join(".claude"))).unwrap();
        assert!(shadowed.status_detail.as_deref().unwrap().contains("shadowed"));
        assert!(r.installations.iter().any(|i| i.name == "notify" && i.format == Format::OpenCodePlugin));
        let npm = r.installations.iter().find(|i| i.name == "opencode-wakatime").unwrap();
        assert_eq!(npm.version.as_deref(), Some("1.0.0"));
    }
}
