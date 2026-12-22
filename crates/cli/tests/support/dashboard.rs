//! The real dashboard server on a test's state directory, answering over HTTP.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ovenspring_daemon::config_tracking::ConfigTracking;
use ovenspring_integrations::channel::slack::{SlackPart, SlackRefusal};
use ovenspring_server::setup::{
    CheckedGitHub, GitHubAccount, GitHubConnection, SetupChecks, SlackSetup, TrackerSetup,
};
use ovenspring_server::{Context, Server};
use ovenspring_store::Store;
use serde_json::Value;

use super::Env;
use super::http::{Response, request};

pub struct Dashboard {
    pub server: Server,
    pub store: Store,
    pub credentials: PathBuf,
    /// For a daemon that runs beside this dashboard, as the resident gives both one.
    pub config_tracking: ConfigTracking,
}

/// Setup's connection checks, which a test that saves no connection never calls.
pub struct NoChecks;

impl SetupChecks for NoChecks {
    fn tracker(&self, _: &Path, _: &TrackerSetup, _: Option<&str>) -> Result<String, String> {
        Err("not checked".into())
    }
    fn slack(&self, _: &SlackSetup) -> Result<String, SlackRefusal> {
        Err(SlackRefusal {
            part: SlackPart::BotToken,
            why: "not checked".into(),
        })
    }
    fn github(&self, _: &Path, _: Option<&str>, _: &str) -> Result<CheckedGitHub, String> {
        Err("not checked".into())
    }
}

impl Dashboard {
    /// The server on `env`'s state, with setup's checks unused.
    pub fn start(env: &Env) -> Dashboard {
        Dashboard::with_checks(env, NoChecks)
    }

    pub fn with_checks(env: &Env, checks: impl SetupChecks + 'static) -> Dashboard {
        Self::serve(
            env.repo.clone(),
            env.state(),
            checks,
            super::no_new_version(),
        )
    }

    /// A fresh directory suffices when the request only reads stored records or versions.
    pub fn read_only(root: &Path, version: ovenspring_server::version::Sources) -> Dashboard {
        let repo = root.join("storefront");
        std::fs::create_dir_all(&repo).unwrap();
        Self::serve(repo, root.join("state"), NoChecks, version)
    }

    fn serve(
        repo: PathBuf,
        state: PathBuf,
        checks: impl SetupChecks + 'static,
        version: ovenspring_server::version::Sources,
    ) -> Dashboard {
        let root = repo.parent().unwrap();
        let credentials = root.join("config/ovenspring/credentials/storefront.toml");
        let store = Store::open(state).unwrap();
        let config_tracking = ConfigTracking::default();
        let server = ovenspring_server::start(
            Context {
                store: store.clone(),
                credentials: credentials.clone(),
                checks: Arc::new(checks),
                home: root.join("home"),
                codex_home: root.join("home/.codex"),
                version,
                repo,
                config_tracking: config_tracking.clone(),
            },
            0,
        )
        .unwrap();
        Dashboard {
            server,
            store,
            credentials,
            config_tracking,
        }
    }

    /// Plants `value` as a held credential.
    pub fn hold(&self, value: &str) {
        let mut held = ovenspring_store::credentials::Credentials::default();
        held.linear.api_key = Some(value.to_owned());
        ovenspring_store::credentials::write(&self.credentials, &held).unwrap();
    }

    /// Stores `token` as the GitHub token setup entered and records a passed GitHub check made for
    /// `remote`: the token and the only repository the base fetch of Run the product uses.
    pub fn connect_github(&self, token: &str, remote: &str) {
        let mut held = ovenspring_store::credentials::read(&self.credentials).unwrap();
        held.github.token = Some(token.to_owned());
        ovenspring_store::credentials::write(&self.credentials, &held).unwrap();
        ovenspring_server::setup::record_connection(
            &self.store,
            &GitHubConnection {
                account: GitHubAccount {
                    login: "kai".into(),
                    from_gh: false,
                },
                remote: remote.to_owned(),
            },
        )
        .unwrap();
    }

    pub fn get(&self, path: &str) -> Response {
        request(self.server.addr, &format!("GET {path}"), None)
    }

    pub fn put(&self, path: &str, body: &Value) -> Response {
        request(self.server.addr, &format!("PUT {path}"), Some(body))
    }

    pub fn post(&self, path: &str, body: &Value) -> Response {
        request(self.server.addr, &format!("POST {path}"), Some(body))
    }

    /// The lines `GET /api/v1/events` lists for `issue`, newest first, of `kind`.
    pub fn events_of(&self, issue: &str, kind: &str) -> Vec<Value> {
        let page = self
            .get(&format!("/api/v1/events?issue={issue}&from=0"))
            .json();
        page["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["kind"] == kind)
            .cloned()
            .collect()
    }
}
