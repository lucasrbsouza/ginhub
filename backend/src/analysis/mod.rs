//! Static analysis of a checked-out repository: which skills/plugins it
//! contains, in which formats, and what risks they carry. Nothing found here
//! is ever executed.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::adapters::common::{self, read_json_file};
use crate::core::{Format, Kind, normalize_name};

/// One installable unit inside a repository.
#[derive(Debug, Clone, Serialize)]
pub struct PackageCandidate {
    /// Stable id inside the analysis (the subpath, or "." for the root).
    pub id: String,
    pub kind: Kind,
    /// Formats this folder satisfies (first = primary).
    pub formats: Vec<Format>,
    pub name: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub license: Option<String>,
    /// Path relative to the repository root ("" for the root).
    pub subpath: String,
    /// Single-file package (OpenCode plugin file).
    pub single_file: bool,
    pub file_count: usize,
    pub total_bytes: u64,
    /// Skills bundled inside a plugin (name, subpath).
    pub bundled_skills: Vec<BundledSkill>,
    pub features: PackageFeatures,
    pub risks: Vec<Risk>,
    /// Frontmatter of SKILL.md (skills only).
    pub frontmatter: Option<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BundledSkill {
    pub name: String,
    pub subpath: String,
}

/// Facts the compatibility evaluator relies on.
#[derive(Debug, Clone, Serialize, Default)]
pub struct PackageFeatures {
    pub claude_only_frontmatter: Vec<String>,
    pub uses_shell_injection: bool,
    pub uses_arguments_placeholder: bool,
    pub uses_claude_plugin_root: bool,
    pub has_openai_yaml: bool,
    pub has_hooks: bool,
    pub has_mcp: bool,
    pub has_agents: bool,
    pub has_commands: bool,
    pub has_scripts: bool,
    pub npm_dependencies: Vec<String>,
    pub name_is_portable: bool,
    pub mentions_tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Risk {
    pub code: &'static str,
    pub level: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepoAnalysis {
    pub packages: Vec<PackageCandidate>,
    pub readme: Option<DocFile>,
    pub license: Option<String>,
    pub symlinks_excluded: Vec<String>,
    /// Shell snippets the maintainer documents for installation. Shown, never run.
    pub documented_commands: Vec<DocumentedCommand>,
    pub declared_tools: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentedCommand {
    pub file: String,
    pub heading: Option<String>,
    pub command: String,
}

/// Frontmatter fields documented only for Claude Code skills.
const CLAUDE_ONLY_FIELDS: &[&str] = &[
    "allowed-tools",
    "disallowed-tools",
    "context",
    "agent",
    "hooks",
    "model",
    "effort",
    "argument-hint",
    "arguments",
    "when_to_use",
    "paths",
    "shell",
    "user-invocable",
    "background",
];

const SCRIPT_EXTS: &[&str] = &["sh", "bash", "zsh", "ps1", "py", "js", "mjs", "cjs", "ts", "rb", "pl", "bat", "cmd"];
const MAX_DEPTH: usize = 6;

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/"))
        .unwrap_or_default()
}

fn walk_dirs(root: &Path) -> Vec<PathBuf> {
    walkdir::WalkDir::new(root)
        .follow_links(false)
        .max_depth(MAX_DEPTH)
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            e.depth() == 0 || (!n.starts_with('.') || n == ".claude-plugin" || n == ".codex-plugin") && n != "node_modules"
        })
        .flatten()
        .filter(|e| e.file_type().is_dir())
        .map(|e| e.into_path())
        .collect()
}

fn dir_stats(dir: &Path) -> (usize, u64, bool) {
    let mut files = 0;
    let mut bytes = 0;
    let mut scripts = false;
    for e in walkdir::WalkDir::new(dir).follow_links(false).into_iter().flatten() {
        if e.file_type().is_file() {
            if e.path().components().any(|c| c.as_os_str() == ".git" || c.as_os_str() == "node_modules") {
                continue;
            }
            files += 1;
            bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            let ext = e.path().extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if SCRIPT_EXTS.contains(&ext.as_str()) {
                scripts = true;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if e.metadata().map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false) {
                    scripts = true;
                }
            }
        }
    }
    (files, bytes, scripts)
}

fn portable_name(name: &str) -> bool {
    let re = regex::Regex::new(r"^[a-z0-9]+(-[a-z0-9]+)*$").expect("static regex");
    name.len() <= 64 && re.is_match(name)
}

fn mentions(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out = Vec::new();
    for (needle, tool) in [
        ("claude code", "claude_code"),
        ("claude-code", "claude_code"),
        ("codex", "codex"),
        ("opencode", "opencode"),
        ("antigravity", "antigravity"),
    ] {
        if lower.contains(needle) && !out.iter().any(|t| t == tool) {
            out.push(tool.to_string());
        }
    }
    out
}

fn skill_features(dir: &Path, fm: &serde_json::Map<String, Value>, body: &str) -> PackageFeatures {
    let shell = regex::Regex::new(r"!`[^`]+`").expect("static regex");
    PackageFeatures {
        claude_only_frontmatter: CLAUDE_ONLY_FIELDS.iter().filter(|f| fm.contains_key(**f)).map(|s| s.to_string()).collect(),
        uses_shell_injection: shell.is_match(body),
        uses_arguments_placeholder: body.contains("$ARGUMENTS"),
        uses_claude_plugin_root: body.contains("${CLAUDE_PLUGIN_ROOT}") || body.contains("CLAUDE_SKILL_DIR"),
        has_openai_yaml: dir.join("agents/openai.yaml").is_file(),
        has_scripts: dir_stats(dir).2,
        name_is_portable: fm.get("name").and_then(Value::as_str).is_some_and(portable_name),
        mentions_tools: mentions(body),
        ..Default::default()
    }
}

fn plugin_features(dir: &Path) -> PackageFeatures {
    let pkg = read_json_file(&dir.join("package.json")).ok().flatten();
    let mut deps = Vec::new();
    if let Some(p) = &pkg {
        for key in ["dependencies", "peerDependencies"] {
            if let Some(obj) = p.get(key).and_then(Value::as_object) {
                deps.extend(obj.keys().cloned());
            }
        }
    }
    PackageFeatures {
        has_hooks: dir.join("hooks/hooks.json").is_file() || dir.join("hooks.json").is_file(),
        has_mcp: dir.join(".mcp.json").is_file() || dir.join("mcp.json").is_file() || dir.join("mcp_config.json").is_file(),
        has_agents: dir.join("agents").is_dir(),
        has_commands: dir.join("commands").is_dir(),
        has_scripts: dir_stats(dir).2,
        npm_dependencies: deps,
        name_is_portable: true,
        ..Default::default()
    }
}

fn risks_for(features: &PackageFeatures, kind: Kind, formats: &[Format]) -> Vec<Risk> {
    let mut r = Vec::new();
    if features.has_scripts {
        r.push(Risk {
            code: "scripts",
            level: "medium",
            detail: "Contains executable scripts. GinHub never runs them, but the AI tool may run them when the skill instructs it to."
                .into(),
        });
    }
    if features.uses_shell_injection {
        r.push(Risk {
            code: "shell_injection",
            level: "medium",
            detail: "Uses !`command` injection: Claude Code runs these commands when the skill loads.".into(),
        });
    }
    if features.has_hooks {
        r.push(Risk { code: "hooks", level: "high", detail: "Registers hooks that run commands automatically during sessions.".into() });
    }
    if features.has_mcp {
        r.push(Risk { code: "mcp", level: "high", detail: "Starts MCP servers (local processes or remote connections).".into() });
    }
    if kind == Kind::Plugin && formats.contains(&Format::OpenCodePlugin) {
        r.push(Risk {
            code: "code_plugin",
            level: "high",
            detail: "OpenCode plugins are JavaScript/TypeScript code that runs inside OpenCode.".into(),
        });
    }
    if !features.npm_dependencies.iter().all(|d| d == "@opencode-ai/plugin") && !features.npm_dependencies.is_empty() {
        r.push(Risk {
            code: "npm_dependencies",
            level: "medium",
            detail: format!("Declares npm dependencies ({}); GinHub does not install them.", features.npm_dependencies.join(", ")),
        });
    }
    r
}

fn json_str(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(common::value_to_string)
}

/// Analyzes a checked-out repository.
pub fn analyze(root: &Path, symlinks_excluded: Vec<String>) -> RepoAnalysis {
    let mut packages: Vec<PackageCandidate> = Vec::new();
    let mut warnings = Vec::new();
    let dirs = walk_dirs(root);

    // Plugins first, so skills inside them can be attributed.
    for dir in &dirs {
        let subpath = rel(root, dir);
        let claude = dir.join(".claude-plugin/plugin.json");
        let codex = dir.join(".codex-plugin/plugin.json");
        let root_manifest = dir.join("plugin.json");
        let ag_alt = [dir.join(".antigravity-plugin/plugin.json"), dir.join(".gemini-plugin/plugin.json")];
        let mut formats = Vec::new();
        let mut manifest: Option<Value> = None;
        if claude.is_file() {
            formats.push(Format::ClaudePlugin);
            manifest = read_json_file(&claude).ok().flatten();
        }
        if codex.is_file() {
            formats.push(Format::CodexPlugin);
            manifest = manifest.or_else(|| read_json_file(&codex).ok().flatten());
        }
        if root_manifest.is_file() {
            let m = read_json_file(&root_manifest).ok().flatten();
            let schema = m.as_ref().and_then(|m| m.get("$schema")).and_then(Value::as_str).unwrap_or("");
            if schema.contains("agent-plugins") && !formats.contains(&Format::CodexPlugin) {
                formats.push(Format::CodexPlugin);
            }
            formats.push(Format::AntigravityPlugin);
            manifest = manifest.or(m);
        } else if ag_alt.iter().any(|p| p.is_file()) {
            formats.push(Format::AntigravityPlugin);
            manifest = manifest.or_else(|| ag_alt.iter().find_map(|p| read_json_file(p).ok().flatten()));
        }
        let pkg_json = read_json_file(&dir.join("package.json")).ok().flatten();
        let is_opencode = pkg_json.as_ref().is_some_and(|p| {
            ["dependencies", "devDependencies", "peerDependencies"]
                .iter()
                .any(|k| p.get(k).and_then(|d| d.get("@opencode-ai/plugin")).is_some())
                || p.get("keywords")
                    .and_then(Value::as_array)
                    .is_some_and(|k| k.iter().any(|x| x.as_str().is_some_and(|s| s.contains("opencode-plugin") || s == "opencode")))
        });
        if is_opencode {
            formats.push(Format::OpenCodePlugin);
        }
        if formats.is_empty() {
            continue;
        }
        let m = manifest.or(pkg_json).unwrap_or(Value::Null);
        let dir_name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "plugin".into());
        let name = json_str(&m, "name").map(|n| n.trim_start_matches('@').replace('/', "-")).unwrap_or(dir_name);
        let (files, bytes, _) = dir_stats(dir);
        let features = plugin_features(dir);
        packages.push(PackageCandidate {
            id: if subpath.is_empty() { ".".into() } else { subpath.clone() },
            kind: Kind::Plugin,
            risks: risks_for(&features, Kind::Plugin, &formats),
            formats,
            name,
            display_name: json_str(&m, "displayName"),
            description: json_str(&m, "description"),
            version: json_str(&m, "version"),
            license: json_str(&m, "license"),
            subpath,
            single_file: false,
            file_count: files,
            total_bytes: bytes,
            bundled_skills: vec![],
            features,
            frontmatter: None,
        });
    }

    // Skills.
    for dir in &dirs {
        let skill_md = dir.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }
        let subpath = rel(root, dir);
        let Some(doc) = common::read_skill_md(&skill_md) else { continue };
        if let Some(err) = &doc.frontmatter_error {
            warnings.push(format!("{}/SKILL.md: {err}", if subpath.is_empty() { "." } else { &subpath }));
        }
        let dir_name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "skill".into());
        let name = doc.name.clone().unwrap_or(dir_name);
        // Attach to the closest enclosing plugin, if any.
        let mut owner: Option<usize> = None;
        for (i, p) in packages.iter().enumerate() {
            if p.kind == Kind::Plugin
                && (p.subpath.is_empty() || subpath.starts_with(&format!("{}/", p.subpath)))
                && owner.is_none_or(|o| packages[o].subpath.len() < p.subpath.len())
            {
                owner = Some(i);
            }
        }
        if let Some(o) = owner {
            packages[o].bundled_skills.push(BundledSkill { name: name.clone(), subpath: subpath.clone() });
        }
        let fm: serde_json::Map<String, Value> = doc.frontmatter.clone().into_iter().collect();
        let mut features = skill_features(dir, &fm, &doc.body);
        if !features.name_is_portable && doc.name.is_none() {
            features.name_is_portable = portable_name(&normalize_name(&name));
        }
        let (files, bytes, _) = dir_stats(dir);
        packages.push(PackageCandidate {
            id: if subpath.is_empty() { ".".into() } else { subpath.clone() },
            kind: Kind::Skill,
            risks: risks_for(&features, Kind::Skill, &[Format::AgentSkill]),
            formats: vec![Format::AgentSkill],
            description: doc.description.clone(),
            version: doc.version(),
            license: doc.license(),
            name,
            display_name: None,
            subpath,
            single_file: false,
            file_count: files,
            total_bytes: bytes,
            bundled_skills: vec![],
            features,
            frontmatter: Some(Value::Object(fm)),
        });
        if doc.description.is_none() {
            warnings.push(format!("skill \"{}\" has no description; tools may not advertise it", packages.last().unwrap().name));
        }
    }

    // Root and package-level ids may collide when a plugin root also holds a
    // SKILL.md; disambiguate skill ids.
    let mut seen = std::collections::HashSet::new();
    for p in packages.iter_mut() {
        if !seen.insert(p.id.clone()) {
            p.id = format!("{}#skill", p.id);
        }
    }

    let readme = ["README.md", "readme.md", "Readme.md", "README"].iter().find_map(|f| {
        let p = root.join(f);
        fs::read_to_string(&p).ok().map(|c| DocFile { path: f.to_string(), content: crate::sources::registry::truncate(&c, 60_000) })
    });
    let declared_tools = readme.as_ref().map(|r| mentions(&r.content)).unwrap_or_default();
    let documented_commands = readme.as_ref().map(|r| install_commands(&r.path, &r.content)).unwrap_or_default();
    let license = detect_license(root);
    if packages.is_empty() {
        warnings.push("No SKILL.md or plugin manifest was found in this repository.".into());
    }
    RepoAnalysis { packages, readme, license, symlinks_excluded, documented_commands, declared_tools, warnings }
}

/// Shell code blocks under headings that mention installation.
pub fn install_commands(file: &str, markdown: &str) -> Vec<DocumentedCommand> {
    let mut out = Vec::new();
    let mut heading: Option<String> = None;
    let mut in_block = false;
    let mut block_is_shell = false;
    let mut buf = String::new();
    for line in markdown.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            if in_block {
                let relevant = heading.as_deref().is_some_and(|h| {
                    let h = h.to_lowercase();
                    h.contains("install") || h.contains("instala") || h.contains("setup") || h.contains("quick start")
                });
                if block_is_shell && relevant && !buf.trim().is_empty() {
                    out.push(DocumentedCommand { file: file.into(), heading: heading.clone(), command: buf.trim().to_string() });
                }
                buf.clear();
                in_block = false;
            } else {
                in_block = true;
                let lang = t.trim_start_matches('`').trim().to_lowercase();
                block_is_shell = lang.is_empty() || ["bash", "sh", "shell", "zsh", "console", "powershell", "ps1"].contains(&lang.as_str());
            }
            continue;
        }
        if in_block {
            buf.push_str(line);
            buf.push('\n');
        } else if let Some(h) = t.strip_prefix('#') {
            heading = Some(h.trim_start_matches('#').trim().to_string());
        }
    }
    out.truncate(20);
    out
}

pub fn detect_license(root: &Path) -> Option<String> {
    for f in ["LICENSE", "LICENSE.md", "LICENSE.txt", "LICENCE", "COPYING"] {
        if let Ok(text) = fs::read_to_string(root.join(f)) {
            let t = text.to_lowercase();
            let id = if t.contains("apache license") && t.contains("version 2.0") {
                "Apache-2.0"
            } else if t.contains("mit license") || t.contains("permission is hereby granted, free of charge") {
                "MIT"
            } else if t.contains("gnu general public license") && t.contains("version 3") {
                "GPL-3.0"
            } else if t.contains("gnu affero general public license") {
                "AGPL-3.0"
            } else if t.contains("mozilla public license") {
                "MPL-2.0"
            } else if t.contains("bsd 3-clause") || t.contains("redistribution and use in source and binary forms") {
                "BSD"
            } else {
                "custom"
            };
            return Some(id.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    #[test]
    fn finds_skills_and_plugins_with_features() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        write(&r.join(".claude-plugin/plugin.json"), r#"{"name":"cave","version":"1.0.0","description":"Cave plugin"}"#);
        write(&r.join("hooks/hooks.json"), "{}");
        write(
            &r.join("skills/cave/SKILL.md"),
            "---\nname: cave\ndescription: Talk short\nallowed-tools: Bash\n---\nRun !`date` with $ARGUMENTS",
        );
        write(&r.join("skills/plain/SKILL.md"), "---\nname: plain\ndescription: Plain skill for codex and opencode\n---\nbody");
        write(&r.join("README.md"), "# Cave\n\n## Installation\n\n```bash\nclaude plugin install cave@cave\n```\n\nWorks with Codex.\n");
        write(&r.join("LICENSE"), "MIT License\n\nPermission is hereby granted, free of charge");
        let a = analyze(r, vec![]);
        let plugin = a.packages.iter().find(|p| p.kind == Kind::Plugin).unwrap();
        assert_eq!(plugin.formats, vec![Format::ClaudePlugin]);
        assert_eq!(plugin.bundled_skills.len(), 2);
        assert!(plugin.risks.iter().any(|r| r.code == "hooks"));
        let cave = a.packages.iter().find(|p| p.name == "cave" && p.kind == Kind::Skill).unwrap();
        assert!(cave.features.uses_shell_injection);
        assert!(cave.features.uses_arguments_placeholder);
        assert_eq!(cave.features.claude_only_frontmatter, vec!["allowed-tools".to_string()]);
        assert_eq!(a.license.as_deref(), Some("MIT"));
        assert_eq!(a.documented_commands.len(), 1);
        assert!(a.declared_tools.contains(&"codex".to_string()));
    }

    #[test]
    fn detects_opencode_and_antigravity_plugins() {
        let tmp = tempfile::tempdir().unwrap();
        let r = tmp.path();
        write(&r.join("oc/package.json"), r#"{"name":"oc-plug","dependencies":{"@opencode-ai/plugin":"1.0.0"}}"#);
        write(&r.join("oc/index.ts"), "export default {}");
        write(&r.join("ag/plugin.json"), r#"{"name":"ag-plug"}"#);
        let a = analyze(r, vec![]);
        assert!(a.packages.iter().any(|p| p.name == "oc-plug" && p.formats.contains(&Format::OpenCodePlugin)));
        assert!(a.packages.iter().any(|p| p.name == "ag-plug" && p.formats.contains(&Format::AntigravityPlugin)));
    }

    #[test]
    fn empty_repo_warns() {
        let tmp = tempfile::tempdir().unwrap();
        let a = analyze(tmp.path(), vec![]);
        assert!(a.packages.is_empty());
        assert!(!a.warnings.is_empty());
    }
}
