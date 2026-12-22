//! The dashboard's HTTP server: the embedded app and its JSON API on `127.0.0.1`, answering only
//! requests addressed to this machine.

#![cfg_attr(
    test,
    allow(
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "Test helpers use concise assertions; production paths remain strict."
    )
)]

mod api;
mod assets;
mod host;
pub mod settings;
pub mod setup;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod types;
pub mod version;

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, TryLockError};
use std::thread::JoinHandle;

use axum::Router;
use ovenspring_daemon::config_tracking::ConfigTracking;
use ovenspring_store::Store;
use tokio::sync::oneshot;

pub use setup::SetupChecks;

/// What the server reads and writes.
pub struct Context {
    /// The repository this dashboard belongs to.
    pub repo: PathBuf,
    pub store: Store,
    /// The repository's credentials file.
    pub credentials: PathBuf,
    /// The connection checks setup and settings run before saving.
    pub checks: Arc<dyn SetupChecks>,
    /// The owner's home and Codex home, where their own MCP servers are defined.
    pub home: PathBuf,
    pub codex_home: PathBuf,
    /// Where the installed and the latest released versions are read.
    pub version: version::Sources,
    /// Shared with the daemon that runs beside this server.
    pub config_tracking: ConfigTracking,
}

/// The dashboard while it serves: dropping it closes its port and its connections, and returns
/// once they are closed.
#[derive(Debug)]
pub struct Server {
    pub addr: SocketAddr,
    connection_writes: Arc<ConnectionWriteLock>,
    /// Dropped to end the serving thread; nothing is ever sent.
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Server {
    /// The address that opens the dashboard.
    pub fn url(&self) -> String {
        format!("http://{}/", self.addr)
    }

    /// Runs `operation` only when no dashboard save currently owns the write lock; while one
    /// does, nothing runs and `None` is returned.
    pub fn try_with_connection_writes<T>(&self, operation: impl FnOnce() -> T) -> Option<T> {
        self.connection_writes.try_with_lock(operation)
    }
}

pub(crate) struct Shared {
    pub context: Context,
    pub versions: version::Known,
    connection_writes: Arc<ConnectionWriteLock>,
}

impl Shared {
    pub(crate) fn with_connection_writes<T>(&self, operation: impl FnOnce() -> T) -> T {
        self.connection_writes.with_lock(operation)
    }
}

#[derive(Default, Debug)]
struct ConnectionWriteLock {
    lock: Mutex<()>,
    #[cfg(test)]
    before_lock: Option<std::sync::mpsc::Sender<()>>,
}

impl ConnectionWriteLock {
    fn with_lock<T>(&self, operation: impl FnOnce() -> T) -> T {
        #[cfg(test)]
        if let Some(before_lock) = &self.before_lock {
            let _ = before_lock.send(());
        }
        let _guard = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        operation()
    }

    fn try_with_lock<T>(&self, operation: impl FnOnce() -> T) -> Option<T> {
        let _guard = match self.lock.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::WouldBlock) => return None,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
        };
        Some(operation())
    }
}

/// Serves the dashboard on `127.0.0.1` from a thread of its own, on `port` while it is free, so
/// the owner's address and bookmarks keep working across restarts; otherwise (or with 0) on any
/// free port. It serves until the returned [`Server`] is dropped.
pub fn start(context: Context, port: u16) -> std::io::Result<Server> {
    start_with_connection_writes(context, port, Arc::default())
}

fn start_with_connection_writes(
    context: Context,
    port: u16,
    connection_writes: Arc<ConnectionWriteLock>,
) -> std::io::Result<Server> {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .or_else(|_| std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    let shared = Arc::new(Shared {
        context,
        versions: version::Known::default(),
        connection_writes: Arc::clone(&connection_writes),
    });
    version::watch_releases(Arc::clone(&shared))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()?;
    let (stop, stopped) = oneshot::channel();
    let thread = std::thread::Builder::new()
        .name("dashboard".into())
        .spawn(move || {
            runtime.block_on(async move {
                match tokio::net::TcpListener::from_std(listener) {
                    Ok(listener) => {
                        tokio::spawn(async move {
                            if let Err(e) = axum::serve(listener, router(shared)).await {
                                eprintln!("ovenspring: the dashboard stopped: {e}");
                            }
                        });
                        // The runtime's end, once this returns, drops the listener and every
                        // connection with it.
                        let _ = stopped.await;
                    }
                    Err(e) => eprintln!("ovenspring: the dashboard could not listen: {e}"),
                }
            });
        })?;
    Ok(Server {
        addr,
        connection_writes,
        stop: Some(stop),
        thread: Some(thread),
    })
}

fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .nest("/api/v1", api::routes())
        .fallback(assets::serve)
        .layer(axum::middleware::from_fn(host::require))
        .with_state(shared)
}
