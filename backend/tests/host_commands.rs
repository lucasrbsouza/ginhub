//! API tests for running official tool commands: tool updates and Claude
//! Code marketplace plugin updates, including the approval of a
//! marketplace-declared command. The tools are small fake programs in a
//! temporary folder; the real ones are never touched.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use ginhub::config::Config;
use ginhub::state::AppState;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    state: AppState,
    app: Router,
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn program(dir: &Path, name: &str, script: &str) {
    let p = dir.join(name);
    write(&p, script);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

async fn setup(host_commands: bool) -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let home = root.join("home");
    let bin = root.join("bin");
    let log = root.join("calls.log");

    // A Claude Code marketplace plugin, as Claude Code records it.
    let cache = home.join(".claude/plugins/cache/m/p/1.0.0");
    write(&cache.join(".claude-plugin/plugin.json"), r#"{"name":"p","version":"1.0.0","description":"Plugin"}"#);
    write(
        &home.join(".claude/plugins/installed_plugins.json"),
        &json!({"version":2,"plugins":{"p@m":[{"scope":"user","installPath":cache,"version":"1.0.0","gitCommitSha":"abc"}]}}).to_string(),
    );
    write(
        &home.join(".claude/plugins/known_marketplaces.json"),
        &json!({"m":{"source":{"source":"git","url": format!("file://{}", root.join("no-such-repo").display())},"installLocation":"/nonexistent"}})
            .to_string(),
    );
    std::fs::create_dir_all(home.join(".config/opencode")).unwrap();
    std::fs::create_dir_all(root.join("projects")).unwrap();

    // Fake tools: record their arguments; `claude plugin update` asks for
    // approval of a marketplace command until --accept-command is given.
    program(
        &bin,
        "claude",
        &format!(
            r#"#!/bin/sh
echo "claude $*" >> '{log}'
if [ "$1" = --version ]; then echo '2.0.0 (Claude Code)'; exit 0; fi
case "$*" in
  *--accept-command\ {SHA}*) echo '{{"command":"update","outcome":"updated","plugin":"p@m"}}'; exit 0 ;;
  "plugin update p@m --scope user --json") echo '{{"command":"update","outcome":"failed","plugin":"p@m","shownCommand":{{"command":"npx demo-installer","sha256":"{SHA}"}}}}'; exit 1 ;;
esac
echo "unexpected arguments" >&2; exit 2
"#,
            log = log.display()
        ),
    );
    program(
        &bin,
        "opencode",
        &format!(
            "#!/bin/sh\necho \"opencode $*\" >> '{}'\nif [ \"$1\" = --version ]; then echo 1.0.0; exit 0; fi\necho upgraded\n",
            log.display()
        ),
    );

    let mut config = Config::for_tests(&root);
    config.host_commands = host_commands;
    config.host_path = Some(vec![bin]);
    let state = ginhub::state::build(config).await.unwrap();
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
    for _ in 0..300 {
        let (_, b) = call(app, "GET", &format!("/api/batches/{batch_id}"), None).await;
        if b["done"] == true {
            return b;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("batch {batch_id} did not finish");
}

fn calls(env: &Env) -> String {
    std::fs::read_to_string(env.root.join("calls.log")).unwrap_or_default()
}

#[tokio::test]
async fn updates_a_tool_with_its_own_command() {
    let env = setup(true).await;
    let (_, status) = call(&env.app, "GET", "/api/host-commands", None).await;
    assert_eq!(status["mode"], "direct");
    assert_eq!(status["available"], true);

    let (code, plan) = call(&env.app, "POST", "/api/tools/opencode/update/plan", None).await;
    assert_eq!(code, StatusCode::OK, "{plan}");
    assert_eq!(plan["command"], "opencode upgrade");
    assert_eq!(plan["runnable"], true);
    assert_eq!(plan["run_via"], "direct");
    assert_eq!(plan["executable"], 1);
    assert!(!calls(&env).contains("upgrade"), "planning runs nothing");

    let (code, _) = call(&env.app, "POST", "/api/tools/update/execute", Some(json!({ "plan_id": plan["plan_id"] }))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "confirmation is required");
    let (code, started) =
        call(&env.app, "POST", "/api/tools/update/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    assert_eq!(code, StatusCode::ACCEPTED, "{started}");
    let batch = wait_batch(&env.app, started["batch_id"].as_str().unwrap()).await;
    let op = &batch["operations"][0];
    assert_eq!(op["kind"], "tool_update");
    assert_eq!(op["status"], "succeeded", "{op}");
    assert_eq!(op["details"]["command"], "opencode upgrade");
    assert_eq!(op["details"]["output"], "upgraded");
    assert_eq!(op["details"]["via"], "direct");
    assert!(calls(&env).contains("opencode upgrade"));

    // The plan is single use.
    let (code, _) = call(&env.app, "POST", "/api/tools/update/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    // Antigravity needs administrator rights: GinHub only shows instructions.
    let (_, plan) = call(&env.app, "POST", "/api/tools/antigravity/update/plan", None).await;
    assert_eq!(plan["runnable"], false);
    assert!(plan["reason"].as_str().unwrap().contains("administrator"));
    let (code, _) = call(&env.app, "POST", "/api/tools/update/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn nothing_runs_when_commands_are_disabled() {
    let env = setup(false).await;
    let (_, status) = call(&env.app, "GET", "/api/host-commands", None).await;
    assert_eq!(status["available"], false);
    assert_eq!(status["reason"], "disabled");
    let (_, plan) = call(&env.app, "POST", "/api/tools/opencode/update/plan", None).await;
    assert_eq!(plan["runnable"], false);
    assert_eq!(plan["runner_reason"], "disabled");
    assert_eq!(plan["command"], "opencode upgrade");
    let (code, _) = call(&env.app, "POST", "/api/tools/update/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(calls(&env).is_empty());
}

#[tokio::test]
async fn updates_a_claude_plugin_after_approving_the_marketplace_command() {
    let env = setup(true).await;
    ginhub::inventory::scan(&env.state, "test").await.unwrap();
    let id: String = sqlx::query_scalar("SELECT id FROM installations WHERE tool = 'claude_code' AND tool_key = 'p@m'")
        .fetch_one(&env.state.db)
        .await
        .unwrap();
    sqlx::query("UPDATE installations SET update_status = 'available', available_version = '1.1.0' WHERE id = ?")
        .bind(&id)
        .execute(&env.state.db)
        .await
        .unwrap();

    let (code, plan) = call(&env.app, "POST", "/api/updates/plan", Some(json!({ "installation_ids": [id] }))).await;
    assert_eq!(code, StatusCode::OK, "{plan}");
    let unit = &plan["units"][0];
    assert_eq!(unit["mechanism"], "command");
    assert_eq!(unit["runnable"], true);
    assert_eq!(unit["commands"][0], "claude plugin update p@m --scope user --json");
    assert_eq!(plan["executable"], 1);
    assert_eq!(plan["commands_only"], 0);

    // First run: Claude Code refuses until a person approves the declared command.
    let (_, started) = call(&env.app, "POST", "/api/updates/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    let batch = wait_batch(&env.app, started["batch_id"].as_str().unwrap()).await;
    let op = &batch["operations"][0];
    assert_eq!(op["status"], "failed", "{op}");
    assert_eq!(op["details"]["approval"]["command"], "npx demo-installer");
    assert_eq!(op["details"]["approval"]["sha256"], SHA);
    assert!(!calls(&env).contains("-y"), "never auto-accepts");

    // Second run with the approval of exactly that command.
    let (_, plan) =
        call(&env.app, "POST", "/api/updates/plan", Some(json!({ "installation_ids": [id], "accept_commands": { id.clone(): SHA } })))
            .await;
    assert_eq!(plan["units"][0]["commands"][0], format!("claude plugin update p@m --scope user --json --accept-command {SHA}"));
    let (_, started) = call(&env.app, "POST", "/api/updates/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    let batch = wait_batch(&env.app, started["batch_id"].as_str().unwrap()).await;
    let op = &batch["operations"][0];
    assert_eq!(op["status"], "succeeded", "{op}");
    assert_eq!(op["details"]["via"], "direct");
    assert!(calls(&env).contains(&format!("claude plugin update p@m --scope user --json --accept-command {SHA}")));

    // A forged approval that is not a SHA-256 makes the unit display-only.
    sqlx::query("UPDATE installations SET update_status = 'available' WHERE id = ?").bind(&id).execute(&env.state.db).await.unwrap();
    let (_, plan) =
        call(&env.app, "POST", "/api/updates/plan", Some(json!({ "installation_ids": [id], "accept_commands": { id.clone(): "-y" } })))
            .await;
    assert_eq!(plan["units"][0]["runnable"], false);
}
