//! Node listener: HTTPS (rustls, ring) on `0.0.0.0:<port>` with the server library routes in node mode.
//! Foreign networks are cut off twice: before the TLS handshake (by connection address) and in the routes.

use std::io;
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use axum_server::accept::Accept;
use tokio::net::TcpStream;
use workflowice_sync::{App, Store};

use super::tls::{self, Identity};
use crate::error::{AppError, AppResult};

/// Drops connections not from private networks or tunnels — before TLS, so internet scanners don't even see the
/// certificate.
#[derive(Clone, Copy, Default)]
pub struct PrivateOnly;

impl<S> Accept<TcpStream, S> for PrivateOnly {
    type Stream = TcpStream;
    type Service = S;
    type Future = std::future::Ready<io::Result<(TcpStream, S)>>;

    fn accept(&self, stream: TcpStream, service: S) -> Self::Future {
        let ok = stream
            .peer_addr()
            .is_ok_and(|a| workflowice_sync::private_peer(a.ip()));
        std::future::ready(if ok {
            let _ = stream.set_nodelay(true);
            Ok((stream, service))
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "not from a private network",
            ))
        })
    }
}

/// Port is busy — a separate result, so another one can be chosen (or the user told).
pub enum BindError {
    Busy,
    Other(AppError),
}

/// Bind a port (`0` — any free one). Listen on all IPv4 addresses: the address filter decides who gets in.
pub fn bind(port: u16) -> Result<TcpListener, BindError> {
    TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port))).map_err(|e| {
        if e.kind() == io::ErrorKind::AddrInUse || e.kind() == io::ErrorKind::PermissionDenied {
            BindError::Busy
        } else {
            BindError::Other(e.into())
        }
    })
}

pub struct Node {
    pub app: App,
    pub port: u16,
    pub addrs: Arc<RwLock<Vec<String>>>,
    handle: axum_server::Handle<SocketAddr>,
    serve: tokio::task::JoinHandle<()>,
    cleanup: tokio::task::JoinHandle<()>,
}

impl Node {
    /// Starts the node on an already bound port. Must be called inside a tokio runtime.
    pub fn start(
        store: Store,
        id: &Identity,
        listener: TcpListener,
        addrs: Vec<String>,
        apps: std::path::PathBuf,
    ) -> AppResult<Node> {
        let port = listener.local_addr()?.port();
        let addrs = Arc::new(RwLock::new(addrs));
        // The phone app: the same folder format and the same routes as on the server.
        let app = App::new(store).with_hub(addrs.clone()).with_apps(apps);
        let cleanup =
            workflowice_sync::spawn_cleanup(app.store.clone(), workflowice_sync::CLEANUP_EVERY);
        let tls = axum_server::tls_rustls::RustlsConfig::from_config(tls::server_config(id)?);
        let acceptor = axum_server::tls_rustls::RustlsAcceptor::new(tls).acceptor(PrivateOnly);
        let handle = axum_server::Handle::new();
        let server = axum_server::from_tcp(listener)?
            .acceptor(acceptor)
            .handle(handle.clone());
        let router = workflowice_sync::router(app.clone());
        let serve = tokio::spawn(async move {
            if let Err(e) = server
                .serve(router.into_make_service_with_connect_info::<SocketAddr>())
                .await
            {
                log::warn!("sync node stopped: {e}");
            }
        });
        Ok(Node {
            app,
            port,
            addrs,
            handle,
            serve,
            cleanup,
        })
    }

    /// Graceful stop: no new connections accepted, in-flight requests get a few seconds, live device
    /// connections are closed (they reconnect later by themselves).
    pub async fn stop(self) {
        self.cleanup.abort();
        self.handle.graceful_shutdown(Some(Duration::from_secs(3)));
        let _ = tokio::time::timeout(Duration::from_secs(5), self.serve).await;
    }

    pub fn set_addrs(&self, list: Vec<String>) {
        if let Ok(mut g) = self.addrs.write() {
            *g = list;
        }
    }
}
