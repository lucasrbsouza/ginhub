//! API tests for enabling/disabling, pinned versions in batch updates and
//! notification deduplication, against a temporary home directory and a local
//! Git repository.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ginhub::config::Config;
use ginhub::core::{NotificationCategory, Priority};
use ginhub::notifications::{EmitOutcome, NewNotification};
use ginhub::state::AppState;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    state: AppState,
    app: Router,
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=GinHub Tests",
            "-c",
            "user.email=tests@ginhub.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "tag.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn skill(version: &str) -> String {
    format!("---\nname: pin-skill\ndescription: Skill used to test pinned versions in GinHub.\n---\n\n# Pin\n\nVersion {version}.\n")
}

async fn setup() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let home = root.join("home");
    write(&home.join(".claude/skills/hello/SKILL.md"), "---\nname: hello\ndescription: Says hello.\n---\nHello.\n");
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    std::fs::create_dir_all(root.join("projects")).unwrap();

    let repo = root.join("src-repo");
    write(&repo.join("SKILL.md"), &skill("1"));
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "v1"]);
    git(&repo, &["tag", "v1.0.0"]);

    let state = ginhub::state::build(Config::for_tests(&root)).await.unwrap();
    let app = ginhub::api::router(state.clone());
    Env { _tmp: tmp, root, state, app }
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri).header("host", "localhost").header("x-ginhub-request", "1");
    let body = match body {
        Some(v) => {
            req = req.header("content-type", "application/json");
            Body::from(serde_json::to_vec(&v).unwrap())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn wait_batch(app: &Router, batch_id: &str) -> Value {
    for _ in 0..200 {
        let (_, b) = call(app, "GET", &format!("/api/batches/{batch_id}"), None).await;
        if b["done"] == true {
            return b;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("batch {batch_id} did not finish");
}

async fn installation_of(app: &Router, name: &str, tool: &str) -> Value {
    let (_, list) = call(app, "GET", &format!("/api/installations?q={name}&tool={tool}"), None).await;
    list["items"].as_array().unwrap().iter().find(|i| i["name"] == name).cloned().unwrap_or(Value::Null)
}

async fn install(env: &Env, reference: Option<&str>, tool: &str) {
    let url = format!("file://{}", env.root.join("src-repo").display());
    let (status, analysis) = call(&env.app, "POST", "/api/install/analyze", Some(json!({ "url": url, "ref": reference }))).await;
    assert_eq!(status, StatusCode::OK, "{analysis}");
    let pkg = &analysis["packages"][0];
    let (status, plan) = call(
        &env.app,
        "POST",
        "/api/install/plan",
        Some(json!({ "analysis_id": analysis["analysis_id"], "selections": [
            { "package_id": pkg["id"], "tool": tool, "scope": "global", "project_id": null }
        ]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    let (_, started) = call(&env.app, "POST", "/api/install/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    let batch = wait_batch(&env.app, started["batch_id"].as_str().unwrap()).await;
    assert_eq!(batch["succeeded"], 1, "{batch}");
}

#[tokio::test]
async fn toggle_edits_the_tool_setting_and_back() {
    let env = setup().await;
    let app = &env.app;
    let settings = env.root.join("home/.claude/settings.json");
    write(&settings, "{\n  \"theme\": \"dark\"\n}\n");
    ginhub::inventory::scan(&env.state, "test").await.unwrap();
    let hello = installation_of(app, "hello", "claude_code").await;
    assert_eq!(hello["status"], "active", "{hello}");

    // Disable: Claude Code's documented skillOverrides setting.
    let (status, plan) = call(app, "POST", "/api/toggle/plan", Some(json!({ "installation_ids": [hello["id"]], "enable": false }))).await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    assert_eq!(plan["executable"], 1, "{plan}");
    // Confirmation is required.
    let (status, _) = call(app, "POST", "/api/toggle/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": false }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, started) = call(app, "POST", "/api/toggle/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{started}");
    let batch = wait_batch(app, started["batch_id"].as_str().unwrap()).await;
    assert_eq!(batch["succeeded"], 1, "{batch}");

    let written: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert_eq!(written["skillOverrides"]["hello"], "off", "{written}");
    assert_eq!(written["theme"], "dark", "other settings are preserved");
    assert_eq!(installation_of(app, "hello", "claude_code").await["status"], "disabled");

    // Enable again: the override is removed.
    let hello = installation_of(app, "hello", "claude_code").await;
    let (_, plan) = call(app, "POST", "/api/toggle/plan", Some(json!({ "installation_ids": [hello["id"]], "enable": true }))).await;
    let (_, started) = call(app, "POST", "/api/toggle/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    let batch = wait_batch(app, started["batch_id"].as_str().unwrap()).await;
    assert_eq!(batch["succeeded"], 1, "{batch}");
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert!(written["skillOverrides"].get("hello").is_none(), "{written}");
    assert_eq!(installation_of(app, "hello", "claude_code").await["status"], "active");

    // The change was backed up and recorded.
    let (_, history) = call(app, "GET", "/api/operations", None).await;
    let kinds: Vec<&str> = history["items"].as_array().unwrap().iter().map(|o| o["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"disable") && kinds.contains(&"enable"), "{kinds:?}");
}

#[tokio::test]
async fn pinned_installations_are_not_moved_by_batch_updates() {
    let env = setup().await;
    let app = &env.app;
    let home = env.root.join("home");
    install(&env, Some("v1.0.0"), "claude_code").await;
    install(&env, None, "codex").await;

    let repo = env.root.join("src-repo");
    write(&repo.join("SKILL.md"), &skill("2"));
    git(&repo, &["commit", "-qam", "v2"]);
    git(&repo, &["tag", "v2.0.0"]);
    ginhub::update_manager::check(&env.state, None).await.unwrap();

    let pinned = installation_of(app, "pin-skill", "claude_code").await;
    let follows = installation_of(app, "pin-skill", "codex").await;
    let (status, plan) =
        call(app, "POST", "/api/updates/plan", Some(json!({ "installation_ids": [pinned["id"], follows["id"]], "policy": "keep_local" })))
            .await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    let units = plan["units"].as_array().unwrap();
    let unit_of = |id: &Value| units.iter().find(|u| &u["installation_id"] == id).unwrap().clone();
    let pinned_unit = unit_of(&pinned["id"]);
    assert_eq!(pinned_unit["pinned_change"], true, "{pinned_unit}");
    assert!(pinned_unit["blocked"].as_str().unwrap_or_default().contains("Pinned"), "{pinned_unit}");
    assert!(unit_of(&follows["id"])["blocked"].is_null(), "{plan}");

    let (_, started) = call(app, "POST", "/api/updates/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    let batch = wait_batch(app, started["batch_id"].as_str().unwrap()).await;
    assert_eq!(batch["succeeded"], 1, "{batch}");
    assert!(std::fs::read_to_string(home.join(".claude/skills/pin-skill/SKILL.md")).unwrap().contains("Version 1."));
    assert!(std::fs::read_to_string(home.join(".agents/skills/pin-skill/SKILL.md")).unwrap().contains("Version 2."));

    // Moving the pinned one is possible when explicitly asked.
    let (_, plan) = call(
        app,
        "POST",
        "/api/updates/plan",
        Some(json!({ "installation_ids": [pinned["id"]], "policy": "keep_local", "include_pinned": true })),
    )
    .await;
    assert!(plan["units"][0]["blocked"].is_null(), "{plan}");
}

#[tokio::test]
async fn notifications_are_deduplicated_and_respect_preferences() {
    let env = setup().await;
    let app = &env.app;
    let make = || {
        let mut n = NewNotification::new("check_failed", NotificationCategory::System, Priority::Low, "test:dedup");
        n.params = json!({ "job": "inventory_scan", "error": "boom" });
        n
    };
    let (first, id) = ginhub::notifications::emit(&env.state, make()).await.unwrap();
    assert!(matches!(first, EmitOutcome::Created));
    let (second, id2) = ginhub::notifications::emit(&env.state, make()).await.unwrap();
    assert!(matches!(second, EmitOutcome::Deduplicated));
    assert_eq!(id, id2, "the repeat points at the stored notification");
    let (_, list) = call(app, "GET", "/api/notifications?event_type=check_failed", None).await;
    assert_eq!(list["total"], 1, "{list}");

    // A category turned off in the center is not stored at all.
    let (_, mut prefs) = call(app, "GET", "/api/settings/notifications", None).await;
    prefs["categories"]["security"]["enabled"] = json!(false);
    let (status, _) = call(app, "PUT", "/api/settings/notifications", Some(prefs)).await;
    assert_eq!(status, StatusCode::OK);
    let (outcome, _) = ginhub::notifications::emit(
        &env.state,
        NewNotification::new("vulnerability_found", NotificationCategory::Security, Priority::High, "test:muted"),
    )
    .await
    .unwrap();
    assert!(matches!(outcome, EmitOutcome::Suppressed));

    // Read state round trip.
    let id = id.unwrap();
    let (status, _) = call(app, "POST", &format!("/api/notifications/{id}/read"), None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, counts) = call(app, "GET", "/api/notifications/counts", None).await;
    assert_eq!(counts["unread"], 0, "{counts}");
}
