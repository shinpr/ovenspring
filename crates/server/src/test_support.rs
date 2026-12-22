use std::path::Path;
use std::sync::Arc;

use ovenspring_integrations::channel::slack::{SlackPart, SlackRefusal};

use crate::{
    Context,
    setup::{CheckedGitHub, SetupChecks, SlackSetup, TrackerSetup},
};

/// Every service refuses, so a section saved through them would be refused; Slack refuses the
/// app-level token.
pub(crate) struct RefusedChecks;

impl SetupChecks for RefusedChecks {
    fn tracker(
        &self,
        _repo: &Path,
        _tracker: &TrackerSetup,
        _github: Option<&str>,
    ) -> Result<String, String> {
        Err("the tracker refused".into())
    }

    fn slack(&self, _slack: &SlackSetup) -> Result<String, SlackRefusal> {
        Err(SlackRefusal {
            part: SlackPart::AppToken,
            why: "Slack refused".into(),
        })
    }

    fn github(
        &self,
        _repo: &Path,
        _token: Option<&str>,
        _base_branch: &str,
    ) -> Result<CheckedGitHub, String> {
        Err("GitHub refused".into())
    }
}

/// A configured repository under `temp`, its services checked by `checks`.
pub(crate) fn configured(temp: &Path, checks: Arc<dyn SetupChecks>) -> Context {
    let repo = temp.join("repo");
    let config_dir = repo.join(".ovenspring");
    let home = temp.join("home");
    let codex_home = home.join(".codex");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::create_dir_all(&codex_home).unwrap();
    std::fs::write(
        config_dir.join("config.toml"),
        r#"
[roles.lead]
cli = "codex"
[roles.executor]
cli = "codex"
[roles.reviewer]
cli = "codex"
[roles.analyzer]
cli = "codex"
[tracker]
kind = "github"
[slack]
channel = "C0123456789"
owners = ["U0123456789"]
[owner]
ways = ["slack"]
"#,
    )
    .unwrap();
    Context {
        repo,
        store: ovenspring_store::Store::open(temp.join("state")).unwrap(),
        credentials: temp.join("credentials.toml"),
        checks,
        home,
        codex_home,
        version: crate::version::Sources {
            executable: temp.join("ovenspring"),
            latest_release: String::new(),
            transport: Arc::new(ovenspring_integrations::http::Ureq::new()),
        },
        config_tracking: ovenspring_daemon::config_tracking::ConfigTracking::default(),
    }
}
