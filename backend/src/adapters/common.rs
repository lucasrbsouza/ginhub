//! Helpers shared by the tool adapters: SKILL.md parsing, directory scans,
//! git provenance and date estimation.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use super::{DiscoveredInstallation, SourceInfo};
use crate::core::time::from_system_time;
use crate::core::{DateConfidence, Format, InstallStatus, Kind, Origin, RefKind, Scope, ToolId};
use crate::filesystem;

/// Parsed `SKILL.md`.
#[derive(Debug, Clone, Default)]
pub struct SkillDoc {
    pub name: Option<String>,
    pub description: Option<String>,
    pub frontmatter: BTreeMap<String, Value>,
    pub body: String,
    pub frontmatter_error: Option<String>,
    pub has_frontmatter: bool,
}

impl SkillDoc {
    pub fn version(&self) -> Option<String> {
        self.frontmatter
            .get("version")
            .or_else(|| self.frontmatter.get("metadata").and_then(|m| m.get("version")))
            .and_then(value_to_string)
    }

    pub fn license(&self) -> Option<String> {
        self.frontmatter.get("license").and_then(value_to_string)
    }
}

pub fn value_to_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Splits YAML frontmatter (`---` on line 1) from the Markdown body.
pub fn parse_skill_md(text: &str) -> SkillDoc {
    let mut doc = SkillDoc::default();
    let normalized = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = normalized.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        doc.body = normalized.to_string();
        return doc;
    }
    let mut yaml = String::new();
    let mut closed = false;
    let mut consumed = 0usize;
    for line in lines.by_ref() {
        consumed += 1;
        if line.trim_end() == "---" {
            closed = true;
            break;
        }
        yaml.push_str(line);
        yaml.push('\n');
    }
    if !closed {
        doc.frontmatter_error = Some("frontmatter is not closed with ---".into());
        doc.body = normalized.to_string();
        return doc;
    }
    let _ = consumed;
    doc.has_frontmatter = true;
    doc.body = lines.collect::<Vec<_>>().join("\n");
    match serde_yaml::from_str::<serde_yaml::Value>(&yaml) {
        Ok(serde_yaml::Value::Mapping(map)) => {
            for (k, v) in map {
                if let Some(key) = k.as_str() {
                    let json_value = serde_json::to_value(&v).unwrap_or(Value::Null);
                    doc.frontmatter.insert(key.to_string(), json_value);
                }
            }
            doc.name = doc.frontmatter.get("name").and_then(value_to_string);
            doc.description = doc.frontmatter.get("description").and_then(value_to_string);
        }
        Ok(serde_yaml::Value::Null) => {}
        Ok(_) => doc.frontmatter_error = Some("frontmatter is not a YAML mapping".into()),
        Err(e) => doc.frontmatter_error = Some(format!("invalid YAML frontmatter: {e}")),
    }
    doc
}

pub fn read_skill_md(path: &Path) -> Option<SkillDoc> {
    let text = fs::read_to_string(path).ok()?;
    Some(parse_skill_md(&text))
}

/// A skill found on disk.
#[derive(Debug, Clone)]
pub struct SkillLocation {
    /// The skill directory (or the `.md` file for single-file skills).
    pub path: PathBuf,
    /// The SKILL.md (or single `.md`) file.
    pub skill_file: PathBuf,
    /// Identifier derived from the path (directory or file stem).
    pub dir_name: String,
}

/// Lists `<root>/<name>/SKILL.md` entries (one level deep).
pub fn scan_skill_dirs(root: &Path) -> Vec<SkillLocation> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else { return out };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        // Follow symlinked skill folders for reading only (tools follow them too).
        if !path.is_dir() {
            continue;
        }
        let skill_file = path.join("SKILL.md");
        if skill_file.is_file() {
            out.push(SkillLocation { path, skill_file, dir_name: name });
        }
    }
    out
}

/// OpenCode-style recursive scan: `<name>/SKILL.md` up to `max_depth`, plus
/// root-level `*.md` files. Hidden entries and `node_modules` are skipped and
/// the search does not descend into a directory that contains `SKILL.md`.
pub fn scan_skill_tree(root: &Path, max_depth: usize, include_root_md: bool) -> Vec<SkillLocation> {
    let mut out = Vec::new();
    if include_root_md && let Ok(entries) = fs::read_dir(root) {
        let mut files: Vec<_> = entries.flatten().filter(|e| e.path().is_file()).collect();
        files.sort_by_key(|e| e.file_name());
        for e in files {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !name.ends_with(".md") {
                continue;
            }
            let stem = name.trim_end_matches(".md").to_string();
            out.push(SkillLocation { path: e.path(), skill_file: e.path(), dir_name: stem });
        }
    }
    fn walk(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<SkillLocation>) {
        if depth > max_depth {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else { return };
        let mut dirs: Vec<_> = entries.flatten().filter(|e| e.path().is_dir()).collect();
        dirs.sort_by_key(|e| e.file_name());
        for e in dirs {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            let path = e.path();
            let skill_file = path.join("SKILL.md");
            if skill_file.is_file() {
                out.push(SkillLocation { path, skill_file, dir_name: name });
            } else {
                walk(&path, depth + 1, max_depth, out);
            }
        }
    }
    walk(root, 1, max_depth, &mut out);
    out
}

/// Best-effort provenance for a folder that is itself a git checkout.
pub fn git_checkout_source(dir: &Path) -> Option<SourceInfo> {
    let git_dir = dir.join(".git");
    if !git_dir.is_dir() {
        return None;
    }
    let config = fs::read_to_string(git_dir.join("config")).ok()?;
    let mut url = None;
    let mut in_origin = false;
    for line in config.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_origin = l == "[remote \"origin\"]";
            continue;
        }
        if in_origin && let Some(rest) = l.strip_prefix("url") {
            url = rest.trim_start().strip_prefix('=').map(|v| v.trim().to_string());
        }
    }
    let url = url?;
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    let (ref_name, commit) = if let Some(r) = head.strip_prefix("ref: ") {
        let branch = r.trim_start_matches("refs/heads/").to_string();
        let commit = fs::read_to_string(git_dir.join(r)).ok().map(|s| s.trim().to_string()).or_else(|| {
            fs::read_to_string(git_dir.join("packed-refs"))
                .ok()
                .and_then(|p| p.lines().find(|l| l.ends_with(r)).map(|l| l.split_whitespace().next().unwrap_or("").to_string()))
        });
        (Some(branch), commit)
    } else {
        (None, Some(head.to_string()))
    };
    Some(SourceInfo {
        url: sanitize_url(&url),
        ref_name,
        ref_kind: Some(RefKind::Branch),
        commit,
        subpath: None,
        evidence: "git checkout (.git/config and HEAD)".into(),
        tree_hash: None,
    })
}

/// Strips credentials from URLs (`https://user:token@host/...`).
pub fn sanitize_url(raw: &str) -> String {
    if let Ok(mut u) = url::Url::parse(raw) {
        if !u.username().is_empty() || u.password().is_some() {
            let _ = u.set_username("");
            let _ = u.set_password(None);
        }
        return u.to_string().trim_end_matches('/').to_string();
    }
    raw.to_string()
}

/// Converts a GitHub `owner/repo` into an HTTPS URL.
pub fn github_url(repo: &str) -> String {
    format!("https://github.com/{}", repo.trim_end_matches(".git"))
}

/// Filesystem-based install date estimate. Always labeled as an estimate.
pub fn estimate_installed_at(path: &Path) -> (Option<DateTime<Utc>>, DateConfidence, Option<String>) {
    match filesystem::estimated_creation(path) {
        Some(t) => (
            Some(from_system_time(t)),
            DateConfidence::Estimated,
            Some("filesystem creation/modification time of the installation folder".into()),
        ),
        None => (None, DateConfidence::Unknown, None),
    }
}

pub fn last_modified(path: &Path) -> Option<DateTime<Utc>> {
    filesystem::latest_mtime(path, 2_000).map(from_system_time)
}

/// Builds a discovered skill entry with sensible defaults.
#[allow(clippy::too_many_arguments)]
pub fn skill_installation(
    tool: ToolId,
    scope: Scope,
    project_path: Option<&Path>,
    loc: &SkillLocation,
    origin: Origin,
    read_only: bool,
    location_label: &str,
) -> DiscoveredInstallation {
    let doc = read_skill_md(&loc.skill_file).unwrap_or_default();
    let mut status = InstallStatus::Active;
    let mut detail = None;
    if let Some(err) = &doc.frontmatter_error {
        status = InstallStatus::Problem;
        detail = Some(err.clone());
    } else if !doc.has_frontmatter || doc.description.is_none() {
        status = InstallStatus::Problem;
        detail = Some("SKILL.md has no `description` in its frontmatter; tools may not advertise it".into());
    }
    let name = doc.name.clone().unwrap_or_else(|| loc.dir_name.clone());
    let (installed_at, confidence, installed_src) = estimate_installed_at(&loc.path);
    let source = if loc.path.is_dir() { git_checkout_source(&loc.path) } else { None };
    let fm: serde_json::Map<String, Value> = doc.frontmatter.clone().into_iter().collect();
    DiscoveredInstallation {
        tool,
        kind: Kind::Skill,
        scope,
        project_path: project_path.map(Path::to_path_buf),
        path: loc.path.clone(),
        tool_key: None,
        origin,
        format: Format::AgentSkill,
        name,
        display_name: None,
        description: doc.description.clone(),
        version: doc.version(),
        version_source: doc.version().map(|_| "SKILL.md frontmatter".to_string()),
        status,
        status_detail: detail,
        read_only,
        source,
        installed_at,
        installed_at_confidence: confidence,
        installed_at_source: installed_src,
        last_modified_at: last_modified(&loc.path),
        homepage: None,
        license: doc.license(),
        metadata: json!({
            "location": location_label,
            "skill_file": loc.skill_file,
            "dir_name": loc.dir_name,
            "frontmatter": fm,
        }),
    }
}

/// Reads a JSON (or JSONC) file, returning `Err(message)` when it is invalid.
pub fn read_json_file(path: &Path) -> Result<Option<Value>, String> {
    match fs::read_to_string(path) {
        Ok(text) => {
            if text.trim().is_empty() {
                return Ok(Some(Value::Object(Default::default())));
            }
            serde_json::from_str(&text)
                .or_else(|_| crate::filesystem::config_edit::parse_jsonc(&text))
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Lists component names inside a plugin directory (for display only).
pub fn plugin_components(dir: &Path) -> Value {
    let list = |sub: &str, files: bool| -> Vec<String> {
        let Ok(entries) = fs::read_dir(dir.join(sub)) else { return vec![] };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| if files { e.path().is_file() } else { e.path().is_dir() })
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .map(|n| n.trim_end_matches(".md").to_string())
            .collect();
        names.sort();
        names
    };
    json!({
        "skills": list("skills", false),
        "commands": list("commands", true),
        "agents": list("agents", true),
        "hooks": dir.join("hooks/hooks.json").is_file() || dir.join("hooks.json").is_file(),
        "mcp": dir.join(".mcp.json").is_file() || dir.join("mcp.json").is_file() || dir.join("mcp_config.json").is_file(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter() {
        let doc = parse_skill_md("---\nname: my-skill\ndescription: Does things\nversion: 1.2.0\n---\n# Body\ntext");
        assert_eq!(doc.name.as_deref(), Some("my-skill"));
        assert_eq!(doc.description.as_deref(), Some("Does things"));
        assert_eq!(doc.version().as_deref(), Some("1.2.0"));
        assert!(doc.body.contains("# Body"));
        assert!(doc.frontmatter_error.is_none());
    }

    #[test]
    fn reports_frontmatter_errors() {
        let doc = parse_skill_md("---\nname: [unclosed\n---\nbody");
        assert!(doc.frontmatter_error.is_some());
        let doc = parse_skill_md("---\nname: x\nno close");
        assert!(doc.frontmatter_error.is_some());
        let doc = parse_skill_md("# no frontmatter");
        assert!(!doc.has_frontmatter);
    }

    #[test]
    fn sanitizes_credentials() {
        assert_eq!(sanitize_url("https://user:tok@github.com/a/b.git"), "https://github.com/a/b.git");
        assert_eq!(sanitize_url("https://github.com/a/b/"), "https://github.com/a/b");
    }

    #[test]
    fn scans_nested_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join("a")).unwrap();
        fs::write(root.join("a/SKILL.md"), "---\nname: a\ndescription: d\n---\n").unwrap();
        fs::create_dir_all(root.join("teams/release")).unwrap();
        fs::write(root.join("teams/release/SKILL.md"), "---\nname: release\ndescription: d\n---\n").unwrap();
        fs::create_dir_all(root.join("node_modules/x")).unwrap();
        fs::write(root.join("node_modules/x/SKILL.md"), "x").unwrap();
        fs::write(root.join("review.md"), "---\nname: review\ndescription: d\n---\n").unwrap();
        let flat = scan_skill_dirs(root);
        assert_eq!(flat.len(), 1);
        let tree = scan_skill_tree(root, 6, true);
        let names: Vec<_> = tree.iter().map(|l| l.dir_name.as_str()).collect();
        assert!(names.contains(&"a"));
        assert!(names.contains(&"release"));
        assert!(names.contains(&"review"));
        assert!(!names.contains(&"x"));
    }
}
