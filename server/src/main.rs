//! Workflowice sync server.
//!
//! `workflowice-sync serve` runs the server (configured via environment variables, see below); `invite [--join <vault>]
//! [--hours N]` prints a link code for the first device (or one more device); `stats`, `devices <vault>` and `revoke
//! <device>` give an overview and revoke devices (service data only: the server can't read the contents).
//!
//! Variables: `WFS_DATA` (data folder, /data), `WFS_LISTEN` (address, 0.0.0.0:8443), `WFS_TLS_CERT` and `WFS_TLS_KEY`
//! (PEM; without them, plain HTTP for running behind a reverse proxy), `WFS_QUOTA_MB` (per-vault limit, 0 means
//! unlimited), `WFS_DOMAIN` (server name from the connection string, for the PC update file URL), `WFS_TRUST_PROXY`
//! (whose X-Real-IP headers to trust: empty means nobody; `1` means anyone, for a container reachable only by the
//! proxy; or the proxy IPs, comma-separated), `WFS_DIRECT` (the direct path over iroh: `off` — default, `public` —
//! with the public iroh relays, or the URL of an own relay), `WFS_DIRECT_TARGET` (where the devices' HTTPS ends: the
//! server's own port when it has a certificate, otherwise the proxy's address — required then), `WFS_DIRECT_PORT`
//! (UDP port of the direct path, 0 — any free one; a fixed one can be forwarded on the router), `WFS_DIRECT_ADDRS`
//! (`IP:port` where devices find that port from outside, comma-separated; with `WFS_DIRECT=none` — no relay — that
//! is the only way in from another network).

use workflowice_sync::{api, store};

use std::path::PathBuf;
use std::process::ExitCode;

fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var("WFS_DATA").unwrap_or_else(|_| "/data".into()))
}

fn open() -> Result<store::Store, String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Data folder {}: {e}", dir.display()))?;
    let mut s =
        store::Store::open(&dir.join("sync.db")).map_err(|e| format!("Server database: {e:?}"))?;
    s.quota = std::env::var("WFS_QUOTA_MB")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
        * 1024
        * 1024;
    Ok(s)
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

async fn serve() -> Result<(), String> {
    let store = open()?;
    let listen: std::net::SocketAddr = std::env::var("WFS_LISTEN")
        .unwrap_or_else(|_| "0.0.0.0:8443".into())
        .parse()
        .map_err(|e| format!("WFS_LISTEN: {e}"))?;
    let trust = api::TrustProxy::parse(&std::env::var("WFS_TRUST_PROXY").unwrap_or_default());
    let mut app = api::App::new(store)
        .with_apps(data_dir().join("app"))
        .with_trust(trust)
        .with_domain(std::env::var("WFS_DOMAIN").ok());
    let tls = std::env::var("WFS_TLS_CERT").is_ok_and(|v| !v.is_empty());
    if let Some(d) = direct(listen, tls).await? {
        app = app.with_direct(d);
        // Revokes made by `workflowice-sync revoke` (another process) reach the allow list within a minute.
        let a = app.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                every.tick().await;
                let a = a.clone();
                let _ = tokio::task::spawn_blocking(move || a.refresh_direct()).await;
            }
        });
    }
    // Purge expired codes once an hour.
    workflowice_sync::spawn_cleanup(app.store.clone(), workflowice_sync::CLEANUP_EVERY);
    let router = api::router(app);
    let handle = axum_server::Handle::new();
    let h = handle.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        h.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
    });
    #[cfg(unix)]
    {
        let h = handle.clone();
        tokio::spawn(async move {
            if let Ok(mut t) =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            {
                t.recv().await;
                h.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
            }
        });
    }
    match (
        std::env::var("WFS_TLS_CERT").ok().filter(|v| !v.is_empty()),
        std::env::var("WFS_TLS_KEY").ok().filter(|v| !v.is_empty()),
    ) {
        (Some(cert), Some(key)) => {
            let tls = axum_server::tls_rustls::RustlsConfig::from_pem_file(&cert, &key)
                .await
                .map_err(|e| format!("Certificate: {e}"))?;
            log::info!(
                "Workflowice Sync {} listening on https://{listen}",
                api::VERSION
            );
            axum_server::bind_rustls(listen, tls)
                .handle(handle)
                .serve(router.into_make_service_with_connect_info::<std::net::SocketAddr>())
                .await
                .map_err(|e| e.to_string())
        }
        _ => {
            log::info!(
                "Workflowice Sync {} listening on http://{listen} (HTTPS at the proxy)",
                api::VERSION
            );
            axum_server::bind(listen)
                .handle(handle)
                .serve(router.into_make_service_with_connect_info::<std::net::SocketAddr>())
                .await
                .map_err(|e| e.to_string())
        }
    }
}

/// The direct path: an iroh endpoint with the node's own key (kept in the data folder) that pipes allowed devices to
/// the HTTPS port. `None` — switched off.
async fn direct(listen: std::net::SocketAddr, tls: bool) -> Result<Option<api::Direct>, String> {
    let setting = std::env::var("WFS_DIRECT").unwrap_or_default();
    let relay =
        workflowice_direct::Relay::parse(&setting).map_err(|e| format!("WFS_DIRECT: {e}"))?;
    if setting.trim().is_empty() || setting.trim() == "off" {
        return Ok(None);
    }
    let target = match std::env::var("WFS_DIRECT_TARGET")
        .ok()
        .filter(|v| !v.is_empty())
    {
        Some(t)
            if t.rsplit_once(':')
                .is_some_and(|(h, p)| !h.is_empty() && p.parse::<u16>().is_ok()) =>
        {
            t
        }
        Some(t) => return Err(format!("WFS_DIRECT_TARGET: expected host:port, got {t}")),
        None if tls => format!("127.0.0.1:{}", listen.port()),
        None => {
            return Err(
                "WFS_DIRECT_TARGET: behind a proxy, set where the devices' HTTPS ends".into(),
            );
        }
    };
    let port: u16 = match std::env::var("WFS_DIRECT_PORT")
        .ok()
        .filter(|p| !p.trim().is_empty())
    {
        None => 0,
        Some(p) => p
            .trim()
            .parse()
            .map_err(|_| format!("WFS_DIRECT_PORT: expected a port number 0–65535, got {p}"))?,
    };
    let secret = node_secret()?;
    let allow = workflowice_direct::Allow::default();
    let ep = workflowice_direct::bind(
        &secret,
        &relay,
        allow.clone(),
        port,
        workflowice_direct::Side::Node,
    )
    .await?;
    log::info!(
        "Direct path on, node key {} (relay: {setting}), to {target}",
        ep.id()
    );
    let node = ep.id().to_string();
    let mut addrs: Vec<String> = std::env::var("WFS_DIRECT_ADDRS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|a| a.parse::<std::net::SocketAddr>().is_ok())
        .map(str::to_string)
        .collect();
    // Its own port on this machine: for a device on the same machine and for tests; on a network the relay or
    // WFS_DIRECT_ADDRS lead to it.
    if let Some(p) = ep.bound_sockets().first().map(|a| a.port()) {
        addrs.push(std::net::SocketAddr::from(([127, 0, 0, 1], p)).to_string());
    }
    addrs.truncate(16);
    tokio::spawn(workflowice_direct::serve(ep, allow.clone(), target));
    Ok(Some(api::Direct {
        allow,
        node,
        relay: setting.trim().to_string(),
        addrs,
    }))
}

/// The node's key: made once, kept only for the owner of the data folder.
fn node_secret() -> Result<[u8; 32], String> {
    let path = data_dir().join("direct.key");
    if let Ok(b) = std::fs::read(&path) {
        return <[u8; 32]>::try_from(b.as_slice())
            .map_err(|_| format!("{}: damaged", path.display()));
    }
    let secret = workflowice_direct::new_secret();
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(
        &mut o
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?,
        &secret,
    )
    .map_err(|e| e.to_string())?;
    Ok(secret)
}

fn admin(args: &[String]) -> Result<(), String> {
    let s = open()?;
    match args.first().map(String::as_str) {
        Some("invite") => {
            let hours: i64 = arg(args, "--hours").and_then(|h| h.parse().ok()).unwrap_or(24).clamp(1, 24 * 30);
            let join = arg(args, "--join");
            let code = s.invite(join.as_deref(), hours * 3_600_000).map_err(|e| format!("{e:?}"))?;
            println!("{code}");
            Ok(())
        }
        Some("stats") => {
            for (v, devs, head, bytes) in s.stats().map_err(|e| format!("{e:?}"))? {
                println!("{v}\tdevices: {devs}\tchanges: {head}\tdata: {:.1} MB", bytes as f64 / 1_048_576.0);
            }
            Ok(())
        }
        Some("devices") => {
            let v = args.get(1).ok_or("Specify a vault (see stats)")?;
            for d in s.all_devices(v).map_err(|e| format!("{e:?}"))? {
                let state = if d.revoked { "revoked" } else { "active" };
                println!("{}\t{}\t{state}\tlast seen {}", d.id, d.name, ago(d.seen_at));
            }
            Ok(())
        }
        Some("new-epoch") => {
            // Run after restoring the database from backup, before starting the server: devices will re-read the log
            // and resend their changes.
            s.new_epoch().map_err(|e| format!("{e:?}"))?;
            println!("New log epoch: devices will re-read the changes and resend their own");
            Ok(())
        }
        Some("revoke") => {
            let d = args.get(1).ok_or("Specify a device (see devices)")?;
            s.admin_revoke(d).map_err(|_| "No such active device".to_string())?;
            println!("Device {d} revoked");
            Ok(())
        }
        _ => Err("Commands: serve | invite [--join <vault>] [--hours N] | stats | devices <vault> | revoke <device> | new-epoch | qr [--width] (string on stdin)".into()),
    }
}

/// Relative time for the admin CLI: "5 min ago", "3 h ago", "2 d ago".
fn ago(at: i64) -> String {
    let m = (store::now_ms() - at).max(0) / 60_000;
    match m {
        0 => "just now".into(),
        1..=59 => format!("{m} min ago"),
        60..=2879 => format!("{} h ago", m / 60),
        _ => format!("{} d ago", m / 1440),
    }
}

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        None | Some("serve") => tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
            .and_then(|rt| rt.block_on(serve())),
        // Docker health check: whether the server listens on its port.
        Some("health") => {
            let port = std::env::var("WFS_LISTEN")
                .ok()
                .and_then(|l| l.rsplit(':').next().map(str::to_string))
                .unwrap_or_else(|| "8443".into());
            std::net::TcpStream::connect_timeout(
                &format!("127.0.0.1:{port}").parse().expect("address"),
                std::time::Duration::from_secs(3),
            )
            .map(|_| ())
            .map_err(|e| format!("the server is not responding: {e}"))
        }
        Some("--version") => {
            println!("{}", api::VERSION);
            Ok(())
        }
        // QR of a string from stdin (the string doesn't show up in the process list) — for `./Workflowice.sh server
        // invite`.
        Some("qr") => (|| {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)
                .map_err(|e| e.to_string())?;
            let text = text.trim();
            if args.iter().any(|a| a == "--width") {
                println!("{}", workflowice_sync::qr::width(text)?);
            } else {
                print!("{}", workflowice_sync::qr::terminal(text)?);
            }
            Ok(())
        })(),
        _ => admin(&args),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}
