use sim_web::{WebAppState, router};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::RwLock;

fn resolve_web_root() -> PathBuf {
    if let Some(root) = std::env::var_os("SOCIO_SIM_WEB_ROOT") {
        return PathBuf::from(root);
    }
    let manifest_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for built in [
        PathBuf::from("frontend/dist"),
        manifest_root.join("frontend/dist"),
    ] {
        if built.join("index.html").is_file() {
            return built;
        }
    }
    let cwd_web = PathBuf::from("web");
    if cwd_web.is_dir() {
        return cwd_web;
    }
    let manifest_rel = manifest_root.join("web");
    if manifest_rel.is_dir() {
        return manifest_rel;
    }
    cwd_web
}

#[tokio::main]
async fn main() {
    let web_root = resolve_web_root();
    let shared = Arc::new(RwLock::new(WebAppState::new(42, 24, web_root.clone())));

    if std::env::args().any(|a| a == "--smoke") {
        let snap = shared.read().await.snapshot();
        println!(
            "SocioSim Web API bridge ready | Tick={} | Regions={} | Corridors={} | ExactSFC={} | WebRoot={}",
            snap.tick,
            snap.regions.len(),
            snap.corridors.len(),
            snap.ledger.exact_conservation_ok,
            web_root.display()
        );
        return;
    }

    let port: u16 = std::env::var("SOCIO_SIM_WEB_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(8787);
    // Containers must listen on 0.0.0.0; local launches keep the loopback default.
    let host: std::net::IpAddr = std::env::var("SOCIO_SIM_WEB_BIND")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(std::net::IpAddr::from([127, 0, 0, 1]));
    let addr = SocketAddr::new(host, port);
    let listener = TcpListener::bind(addr)
        .await
        .expect("Failed to bind sim-web HTTP server port");

    println!(
        "SocioSim Web Workbench listening at http://{addr} (serving {})",
        web_root.display()
    );
    axum::serve(listener, router(shared))
        .await
        .expect("sim-web HTTP server failed");
}
