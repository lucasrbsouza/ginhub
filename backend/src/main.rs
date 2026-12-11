//! GinHub server entry point.
//!
//! `ginhub` starts the HTTP server and the background worker.
//! `ginhub healthcheck` probes `/api/health` (used by the Docker HEALTHCHECK,
//! so the image needs no curl).
//! `ginhub host-agent --data-dir <dir>` runs the host agent, which lets a
//! GinHub container run official tool commands on the host.

use std::time::Duration;

use ginhub::config::Config;
use tracing_subscriber::EnvFilter;

fn init_tracing() {
    let filter = EnvFilter::try_from_env("GINHUB_LOG").unwrap_or_else(|_| EnvFilter::new("info,tower_http=warn,sqlx=warn"));
    let json = std::env::var("GINHUB_LOG_FORMAT").map(|v| v == "json").unwrap_or(false);
    let builder = tracing_subscriber::fmt().with_env_filter(filter).with_target(true);
    if json {
        builder.json().flatten_event(true).init();
    } else {
        builder.init();
    }
}

async fn healthcheck() -> i32 {
    let bind = std::env::var("GINHUB_BIND").unwrap_or_else(|_| "127.0.0.1:8484".into());
    let port = bind.rsplit(':').next().unwrap_or("8484");
    let url = format!("http://127.0.0.1:{port}/api/health");
    let client = reqwest::Client::builder().timeout(Duration::from_secs(5)).build();
    match client {
        Ok(c) => match c.get(&url).header("Host", "localhost").send().await {
            Ok(r) if r.status().is_success() => 0,
            Ok(r) => {
                eprintln!("unhealthy: HTTP {}", r.status());
                1
            }
            Err(e) => {
                eprintln!("unhealthy: {e}");
                1
            }
        },
        Err(_) => 1,
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown requested");
}

const AGENT_USAGE: &str = "usage: ginhub host-agent --data-dir <GinHub data folder> [--home <home folder>]";

async fn host_agent(args: &[String]) -> anyhow::Result<()> {
    let mut data_dir = None;
    let mut home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--data-dir" => data_dir = it.next().map(std::path::PathBuf::from),
            "--home" => home = it.next().map(std::path::PathBuf::from),
            "-h" | "--help" => {
                println!("{AGENT_USAGE}");
                return Ok(());
            }
            other => anyhow::bail!("unknown argument {other:?}\n{AGENT_USAGE}"),
        }
    }
    let data_dir = data_dir.ok_or_else(|| anyhow::anyhow!("{AGENT_USAGE}"))?;
    let home = home.ok_or_else(|| anyhow::anyhow!("HOME is not set; pass --home"))?;
    if !data_dir.join("ginhub.db").exists() {
        anyhow::bail!("{} is not a GinHub data folder (no ginhub.db); start GinHub once first", data_dir.display());
    }
    let dirs = ginhub::host_commands::search_path(&home, None);
    let opts = ginhub::host_commands::agent::AgentOptions { data_dir, home, dirs };
    ginhub::host_commands::agent::serve(opts, shutdown_signal()).await
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("healthcheck") {
        std::process::exit(healthcheck().await);
    }
    init_tracing();
    if args.get(1).map(String::as_str) == Some("host-agent") {
        if let Err(e) = host_agent(&args[2..]).await {
            tracing::error!(error = %format!("{e:#}"), "host agent failed");
            std::process::exit(1);
        }
        return;
    }
    if let Err(e) = run().await {
        tracing::error!(error = %format!("{e:#}"), "fatal error");
        std::process::exit(1);
    }
}

async fn run() -> anyhow::Result<()> {
    let config = Config::from_env()?;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        bind = %config.bind,
        data_dir = %config.data_dir.display(),
        home = %config.home.display(),
        project_roots = ?config.project_roots,
        "starting GinHub"
    );
    if config.access_token.is_none() && !config.bind.ip().is_loopback() {
        tracing::warn!(
            "listening on a non-loopback address without GINHUB_ACCESS_TOKEN; anyone who can reach this port can manage your tools"
        );
    }
    let state = ginhub::state::build(config.clone()).await?;
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let handles = ginhub::background_worker::start(state.clone(), shutdown_rx).await?;

    let app = ginhub::api::router(state.clone());
    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(address = %listener.local_addr()?, "listening");
    axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await?;

    let _ = shutdown_tx.send(true);
    // Give running jobs a moment to stop; interrupted work is recovered at the next start.
    let wait = futures::future::join_all(handles);
    if tokio::time::timeout(Duration::from_secs(10), wait).await.is_err() {
        tracing::warn!("background tasks did not stop in time");
    }
    state.db.close().await;
    tracing::info!("stopped");
    Ok(())
}
