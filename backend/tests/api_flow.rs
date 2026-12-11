//! End-to-end API tests against a temporary home directory and a local Git
//! repository: discovery, install, update detection, update with local
//! modifications, rollback, removal, request protection and Web Push delivery
//! to a mock push service (the payload is decrypted and checked).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ginhub::config::Config;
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
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const SKILL_V1: &str = "---\nname: demo-skill\ndescription: Demo skill used by the GinHub tests. Works with Claude Code and Codex.\n---\n\n# Demo\n\nVersion one.\n";
const SKILL_V2: &str = "---\nname: demo-skill\ndescription: Demo skill used by the GinHub tests. Works with Claude Code and Codex.\n---\n\n# Demo\n\nVersion two.\n";

async fn setup() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_path_buf();
    let home = root.join("home");
    // A pre-existing, user-created skill and the tools' config folders.
    write(&home.join(".claude/skills/hello/SKILL.md"), "---\nname: hello\ndescription: Says hello.\n---\nHello.\n");
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    std::fs::create_dir_all(home.join(".config/opencode")).unwrap();
    std::fs::create_dir_all(root.join("projects")).unwrap();

    // Source repository.
    let repo = root.join("src-repo");
    write(&repo.join("README.md"), "# Demo\n\nA demo skill for Claude Code and Codex.\n");
    write(&repo.join("skills/demo-skill/SKILL.md"), SKILL_V1);
    write(&repo.join("skills/demo-skill/reference.md"), "Reference v1\n");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "v1"]);
    git(&repo, &["tag", "v1.0.0"]);

    let config = Config::for_tests(&root);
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
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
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

async fn wait_op(app: &Router, op_id: &str) -> Value {
    for _ in 0..200 {
        let (_, o) = call(app, "GET", &format!("/api/operations/{op_id}"), None).await;
        if !matches!(o["status"].as_str(), Some("pending" | "running")) {
            return o;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("operation {op_id} did not finish");
}

async fn installation_of(app: &Router, name: &str, tool: &str) -> Value {
    let (_, list) = call(app, "GET", &format!("/api/installations?q={name}&tool={tool}"), None).await;
    list["items"].as_array().unwrap().iter().find(|i| i["name"] == name).cloned().unwrap_or(Value::Null)
}

#[tokio::test]
async fn request_protection() {
    let env = setup().await;
    // Unknown Host header (DNS rebinding) is rejected.
    let req = Request::builder().uri("/api/dashboard").header("host", "evil.example").body(Body::empty()).unwrap();
    assert_eq!(env.app.clone().oneshot(req).await.unwrap().status(), StatusCode::FORBIDDEN);
    // Mutations without the CSRF header are rejected.
    let req = Request::builder().method("POST").uri("/api/inventory/scan").header("host", "localhost").body(Body::empty()).unwrap();
    assert_eq!(env.app.clone().oneshot(req).await.unwrap().status(), StatusCode::FORBIDDEN);
    // Cross-origin mutations are rejected even with the header.
    let req = Request::builder()
        .method("POST")
        .uri("/api/notifications/read-all")
        .header("host", "localhost")
        .header("origin", "https://evil.example")
        .header("x-ginhub-request", "1")
        .body(Body::empty())
        .unwrap();
    assert_eq!(env.app.clone().oneshot(req).await.unwrap().status(), StatusCode::FORBIDDEN);
    // Reads work.
    let (status, health) = call(&env.app, "GET", "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["database"], true);
    // Executing without explicit confirmation is refused.
    let (status, err) = call(&env.app, "POST", "/api/remove/execute", Some(json!({ "plan_id": "x" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(err["error"]["code"], "confirmation_required");
}

#[tokio::test]
async fn access_token_is_enforced() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config::for_tests(tmp.path());
    config.access_token = Some("s3cret-token-value".into());
    let state = ginhub::state::build(config).await.unwrap();
    let app = ginhub::api::router(state);
    let (status, _) = call(&app, "GET", "/api/dashboard", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, meta) = call(&app, "GET", "/api/meta", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(meta["access_token_required"], true);
    assert!(meta.get("home").is_none(), "paths must not leak before authentication");
    let req = Request::builder()
        .uri("/api/dashboard")
        .header("host", "localhost")
        .header("authorization", "Bearer s3cret-token-value")
        .body(Body::empty())
        .unwrap();
    assert_eq!(app.clone().oneshot(req).await.unwrap().status(), StatusCode::OK);
    let (status, _) = call(&app, "POST", "/api/auth", Some(json!({ "token": "wrong" }))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn discover_install_update_rollback_remove() {
    let env = setup().await;
    let app = &env.app;
    let home = env.root.join("home");

    // --- Discovery -------------------------------------------------------
    ginhub::inventory::scan(&env.state, "test").await.unwrap();
    let hello = installation_of(app, "hello", "claude_code").await;
    assert_eq!(hello["scope"], "global");
    assert_eq!(hello["origin"], "user");
    assert_ne!(hello["installed_at_confidence"], "proven", "dates from file times must not be presented as proven: {hello}");

    // --- Install from a Git URL -----------------------------------------
    let url = format!("file://{}", env.root.join("src-repo").display());
    let (status, analysis) = call(app, "POST", "/api/install/analyze", Some(json!({ "url": url }))).await;
    assert_eq!(status, StatusCode::OK, "{analysis}");
    let pkg = analysis["packages"].as_array().unwrap().iter().find(|p| p["name"] == "demo-skill").expect("skill detected").clone();
    assert_eq!(pkg["kind"], "skill");
    let (status, plan) = call(
        app,
        "POST",
        "/api/install/plan",
        Some(json!({ "analysis_id": analysis["analysis_id"], "selections": [
            { "package_id": pkg["id"], "tool": "claude_code", "scope": "global", "project_id": null },
            { "package_id": pkg["id"], "tool": "codex", "scope": "global", "project_id": null }
        ]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    assert_eq!(plan["executable"], 2, "{plan}");
    let (status, started) = call(app, "POST", "/api/install/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let batch = wait_batch(app, started["batch_id"].as_str().unwrap()).await;
    assert_eq!(batch["succeeded"], 2, "{batch}");

    let claude_path = home.join(".claude/skills/demo-skill/SKILL.md");
    let codex_path = home.join(".agents/skills/demo-skill/SKILL.md");
    assert_eq!(std::fs::read_to_string(&claude_path).unwrap(), SKILL_V1);
    assert_eq!(std::fs::read_to_string(&codex_path).unwrap(), SKILL_V1);
    assert!(home.join(".claude/skills/demo-skill/reference.md").exists());

    // A plan is single-use.
    let (status, _) = call(app, "POST", "/api/install/execute", Some(json!({ "plan_id": plan["plan_id"], "confirm": true }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let inst = installation_of(app, "demo-skill", "claude_code").await;
    assert_eq!(inst["managed_by_hub"], true, "{inst}");
    assert_eq!(inst["installed_at_confidence"], "proven", "{inst}");
    let inst_id = inst["id"].as_str().unwrap().to_string();

    // --- Update detection -----------------------------------------------
    let repo = env.root.join("src-repo");
    write(&repo.join("skills/demo-skill/SKILL.md"), SKILL_V2);
    git(&repo, &["commit", "-qam", "v2"]);
    ginhub::update_manager::check(&env.state, None).await.unwrap();
    let (_, updates) = call(app, "GET", "/api/updates?update=available", None).await;
    // Two folders, each loaded by two tools (~/.claude/skills: Claude Code and
    // OpenCode; ~/.agents/skills: Codex and OpenCode).
    let demo: Vec<&Value> = updates["items"].as_array().unwrap().iter().filter(|u| u["name"] == "demo-skill").collect();
    let paths: std::collections::BTreeSet<&str> = demo.iter().map(|u| u["path"].as_str().unwrap()).collect();
    assert_eq!(paths.len(), 2, "{updates}");
    let tools: std::collections::BTreeSet<&str> = demo.iter().map(|u| u["tool"].as_str().unwrap()).collect();
    assert_eq!(tools, ["claude_code", "codex", "opencode"].into_iter().collect(), "{updates}");
    let (_, notes) = call(app, "GET", "/api/notifications?event_type=integration_update_available", None).await;
    // One notification per folder, even though each folder is loaded by two tools.
    assert_eq!(notes["total"], 2, "update notifications stored once per folder: {notes}");

    // --- Local modification is detected and protected --------------------
    write(&home.join(".claude/skills/demo-skill/reference.md"), "Reference edited locally\n");
    write(&home.join(".claude/skills/demo-skill/my-notes.md"), "personal notes\n");
    let (status, up) = call(app, "POST", "/api/updates/plan", Some(json!({ "installation_ids": [inst_id], "policy": "keep_local" }))).await;
    assert_eq!(status, StatusCode::OK, "{up}");
    let unit = &up["units"][0];
    assert_eq!(unit["baseline_known"], true);
    assert!(unit["local_modifications"]["modified"].as_array().unwrap().iter().any(|f| f == "reference.md"), "{unit}");
    assert!(unit["preserved_files"].as_array().unwrap().iter().any(|f| f == "my-notes.md"), "{unit}");
    assert!(unit["changes"]["modified"].as_array().unwrap().iter().any(|f| f == "SKILL.md"), "{unit}");

    let (status, started) = call(app, "POST", "/api/updates/execute", Some(json!({ "plan_id": up["plan_id"], "confirm": true }))).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let batch = wait_batch(app, started["batch_id"].as_str().unwrap()).await;
    assert_eq!(batch["succeeded"], 1, "{batch}");
    let update_op = batch["operations"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(std::fs::read_to_string(&claude_path).unwrap(), SKILL_V2);
    assert_eq!(std::fs::read_to_string(home.join(".claude/skills/demo-skill/reference.md")).unwrap(), "Reference edited locally\n");
    assert_eq!(std::fs::read_to_string(home.join(".claude/skills/demo-skill/my-notes.md")).unwrap(), "personal notes\n");
    // The Codex installation is independent and still on v1.
    assert_eq!(std::fs::read_to_string(&codex_path).unwrap(), SKILL_V1);

    // --- Rollback restores the previous files ----------------------------
    let (status, rb) = call(app, "GET", &format!("/api/operations/{update_op}/rollback"), None).await;
    assert_eq!(status, StatusCode::OK, "{rb}");
    assert_eq!(rb["restores_content"], true);
    let (status, rb_op) = call(app, "POST", &format!("/api/operations/{update_op}/rollback"), Some(json!({ "confirm": true }))).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let rb_op = wait_op(app, rb_op["operation_id"].as_str().unwrap()).await;
    assert_eq!(rb_op["status"], "succeeded", "{rb_op}");
    assert_eq!(std::fs::read_to_string(&claude_path).unwrap(), SKILL_V1);
    assert_eq!(std::fs::read_to_string(&codex_path).unwrap(), SKILL_V1);

    // --- Removal (Claude Code only) --------------------------------------
    let inst = installation_of(app, "demo-skill", "claude_code").await;
    let (status, rm) = call(app, "POST", "/api/remove/plan", Some(json!({ "installation_ids": [inst["id"]] }))).await;
    assert_eq!(status, StatusCode::OK, "{rm}");
    assert_eq!(rm["executable"], 1, "{rm}");
    let (_, started) = call(app, "POST", "/api/remove/execute", Some(json!({ "plan_id": rm["plan_id"], "confirm": true }))).await;
    let batch = wait_batch(app, started["batch_id"].as_str().unwrap()).await;
    assert_eq!(batch["succeeded"], 1, "{batch}");
    assert!(!home.join(".claude/skills/demo-skill").exists());
    assert!(codex_path.exists(), "removing from one tool must not touch the others");
    assert!(home.join(".claude/skills/hello/SKILL.md").exists(), "unrelated skills are untouched");
    let backup_op = batch["operations"][0].clone();
    assert!(backup_op["backup_id"].is_string(), "removal keeps a backup: {backup_op}");

    // History lists the operations.
    let (_, history) = call(app, "GET", "/api/operations", None).await;
    let kinds: Vec<&str> = history["items"].as_array().unwrap().iter().map(|o| o["kind"].as_str().unwrap()).collect();
    for k in ["install", "update", "rollback", "remove"] {
        assert!(kinds.contains(&k), "missing {k} in {kinds:?}");
    }
}

// --- Web Push -----------------------------------------------------------

#[derive(Clone, Default)]
struct Received {
    requests: Arc<tokio::sync::Mutex<Vec<(axum::http::HeaderMap, Vec<u8>)>>>,
}

/// RFC 8291 decryption (user-agent side) to check what the server sent.
fn decrypt(body: &[u8], ua_secret: &p256::SecretKey, auth: &[u8]) -> Vec<u8> {
    use aes_gcm::aead::Aead;
    use aes_gcm::{Aes128Gcm, KeyInit, Nonce};
    use p256::elliptic_curve::sec1::ToSec1Point;
    let salt = &body[0..16];
    let idlen = body[20] as usize;
    let as_public = &body[21..21 + idlen];
    let ciphertext = &body[21 + idlen..];
    let as_key = p256::PublicKey::from_sec1_bytes(as_public).unwrap();
    let shared = p256::ecdh::diffie_hellman(ua_secret.to_nonzero_scalar(), as_key.as_affine());
    let ua_public = ua_secret.public_key().to_sec1_point(false);
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(ua_public.as_bytes());
    info.extend_from_slice(as_public);
    let mut ikm = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(auth), shared.raw_secret_bytes()).expand(&info, &mut ikm).unwrap();
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).unwrap();
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
    let cipher = Aes128Gcm::new_from_slice(&cek).unwrap();
    let mut plain = cipher.decrypt(&Nonce::from(nonce), ciphertext).unwrap();
    // Strip the padding delimiter (0x02 for the last record) and zeros.
    while plain.last() == Some(&0) {
        plain.pop();
    }
    assert_eq!(plain.pop(), Some(2));
    plain
}

#[tokio::test]
async fn web_push_delivery_without_frontend() {
    use p256::elliptic_curve::sec1::ToSec1Point;
    let env = setup().await;

    // Mock push service.
    let received = Received::default();
    let r2 = received.clone();
    let mock = Router::new().route(
        "/push/{id}",
        axum::routing::post(move |headers: axum::http::HeaderMap, body: axum::body::Bytes| {
            let r = r2.clone();
            async move {
                r.requests.lock().await.push((headers, body.to_vec()));
                StatusCode::CREATED
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });

    // Browser-side keys.
    let ua_secret = <p256::SecretKey as p256::elliptic_curve::Generate>::generate();
    let p256dh = B64.encode(ua_secret.public_key().to_sec1_point(false).as_bytes());
    let auth = [7u8; 16];
    let endpoint = format!("http://{addr}/push/abc");
    let (status, sub) = call(
        &env.app,
        "POST",
        "/api/push/subscriptions",
        Some(json!({ "endpoint": endpoint, "keys": { "p256dh": p256dh, "auth": B64.encode(auth) }, "label": "Test browser" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sub}");

    // A background event (no frontend connected): a notification is stored
    // first, then delivered by the delivery queue.
    let (outcome, id) = ginhub::notifications::emit(
        &env.state,
        ginhub::notifications::NewNotification::new(
            "tool_update_available",
            ginhub::core::NotificationCategory::Tools,
            ginhub::core::Priority::Medium,
            "test:claude:1.1.0",
        )
        .params(json!({ "tool": "Claude Code", "installed": "1.0.0", "available": "1.1.0" }))
        .tool(ginhub::core::ToolId::ClaudeCode),
    )
    .await
    .unwrap();
    assert!(matches!(outcome, ginhub::notifications::EmitOutcome::Created));
    let id = id.unwrap();
    let stats = ginhub::notification_delivery::deliver_due(&env.state).await.unwrap();
    assert_eq!(stats.sent, 1, "{stats:?}");

    let reqs = received.requests.lock().await;
    assert_eq!(reqs.len(), 1);
    let (headers, body) = &reqs[0];
    assert_eq!(headers["content-encoding"], "aes128gcm");
    assert!(headers["authorization"].to_str().unwrap().starts_with("vapid t="));
    assert!(headers.contains_key("ttl"));
    let payload: Value = serde_json::from_slice(&decrypt(body, &ua_secret, &auth)).unwrap();
    assert_eq!(payload["id"], id);
    assert!(payload["title"].as_str().unwrap().contains("Claude Code"), "{payload}");
    assert!(payload["url"].as_str().unwrap().starts_with('/'), "{payload}");
    drop(reqs);

    // The same event again is deduplicated: no second push.
    let (outcome, _) = ginhub::notifications::emit(
        &env.state,
        ginhub::notifications::NewNotification::new(
            "tool_update_available",
            ginhub::core::NotificationCategory::Tools,
            ginhub::core::Priority::Medium,
            "test:claude:1.1.0",
        )
        .params(json!({ "tool": "Claude Code", "installed": "1.0.0", "available": "1.1.0" })),
    )
    .await
    .unwrap();
    assert!(!matches!(outcome, ginhub::notifications::EmitOutcome::Created));

    // The notification is in the center and marked as delivered.
    let (_, n) = call(&env.app, "GET", &format!("/api/notifications/{id}"), None).await;
    assert!(n["read_at"].is_null());
    assert_eq!(n["delivery"]["sent"], 1, "{n}");
}

#[tokio::test]
async fn gone_subscription_is_disabled_and_notification_kept() {
    use p256::elliptic_curve::sec1::ToSec1Point;
    let env = setup().await;
    let mock = Router::new().route("/push/{id}", axum::routing::post(|| async { StatusCode::GONE }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let ua_secret = <p256::SecretKey as p256::elliptic_curve::Generate>::generate();
    let p256dh = B64.encode(ua_secret.public_key().to_sec1_point(false).as_bytes());
    let (status, _) = call(
        &env.app,
        "POST",
        "/api/push/subscriptions",
        Some(json!({ "endpoint": format!("http://{addr}/push/x"), "keys": { "p256dh": p256dh, "auth": B64.encode([1u8; 16]) } })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, test) = call(&env.app, "POST", "/api/push/test", Some(json!({}))).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    ginhub::notification_delivery::deliver_due(&env.state).await.unwrap();
    let (_, subs) = call(&env.app, "GET", "/api/push/subscriptions", None).await;
    assert_eq!(subs["items"][0]["enabled"], false, "{subs}");
    let (status, n) = call(&env.app, "GET", &format!("/api/notifications/{}", test["notification_id"].as_str().unwrap()), None).await;
    assert_eq!(status, StatusCode::OK, "the notification stays in the center when push fails: {n}");
}
