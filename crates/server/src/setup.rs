//! Setup, in three steps the saved state decides: Connect writes `.ovenspring/config.toml` in the
//! repository and the credentials outside it; Run the product settles `[app]`; Set the goal is
//! the goal's own save. Each connection and each product start is checked before it is written.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use ovenspring_core::config::{
    AppConfig, CONFIG_FILE, Cli, Config, ConfigError, MergeBy, MergeConfig, OwnerConfig,
    PORT_COUNT_KEY, RepoConfig, Roles, SlackConfig, SlackPlace, TrackerConfig, TrackerKind, Way,
    check_port_count, default_port_count,
};
use ovenspring_core::output::RunCommandsOutput;
use ovenspring_daemon::product_run::{self, RunCheck};
use ovenspring_daemon::token_account::TokenAccount;
use ovenspring_daemon::{DaemonError, history, records, worktree};
use ovenspring_integrations::channel::slack::{SlackPart, SlackRefusal};
use ovenspring_integrations::channel::{Place, slack};
use ovenspring_store::Store;
use ovenspring_store::credentials::{self, Credentials};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::Context;

/// Connect's save: the connections and the agent every role starts on.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetupRequest {
    pub cli: Cli,
    pub tracker: TrackerSetup,
    /// How deep intake follows a tree of sub-issues, saved as `tracker.depth`.
    pub depth: u32,
    /// How the owner talks with the factory; one or both.
    pub ways: Vec<Way>,
    /// Present exactly when Slack is chosen.
    pub slack: Option<SlackSetup>,
    pub repo: RepoSetup,
    pub github: GitHubSetup,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum TrackerSetup {
    Linear { team: String, api_key: String },
    Github,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlackSetup {
    pub bot_token: String,
    pub app_token: String,
    /// Absent from a request that predates the choice, which meant a channel.
    #[serde(default)]
    pub place: SlackPlace,
    /// The channel's ID; not read with a direct message.
    pub channel: Option<String>,
    /// The owner's Slack member id; with a direct message, the member the factory talks with.
    pub owner: String,
}

impl SlackSetup {
    /// Where these details have the factory talk. A channel with no channel ID is refused here,
    /// before Slack is contacted.
    pub fn place(&self) -> Result<Place, SlackRefusal> {
        match self.place {
            SlackPlace::Channel => entered(self.channel.as_deref())
                .map(|channel| Place::Channel(channel.to_owned()))
                .ok_or_else(|| SlackRefusal {
                    part: SlackPart::Channel,
                    why: "Enter the Slack channel ID.".into(),
                }),
            SlackPlace::DirectMessage => Ok(Place::DirectMessage(self.owner.trim().to_owned())),
        }
    }
}

/// Where a Slack check's refusal is shown: Setup, or the Settings section saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlackForm {
    Setup,
    /// Settings `slack`: SlackRow, and OwnersRow, which saves through it.
    Slack,
    /// Settings `ways`: WaysRow adding Slack.
    Ways,
}

/// The key a Slack check's refusal of `part` is answered under, in `form` with `place` drafted:
/// the field that shows it, or `slack` for the form's Slack part as a whole.
pub(crate) fn slack_refusal_key(
    form: SlackForm,
    part: SlackPart,
    place: SlackPlace,
) -> &'static str {
    match form {
        // Setup's member and direct-message refusals stay on the check's result line.
        SlackForm::Setup => match part {
            SlackPart::ChannelScopes => "bot_token",
            SlackPart::BotToken
            | SlackPart::AppToken
            | SlackPart::Channel
            | SlackPart::Member
            | SlackPart::DirectMessage => "slack",
        },
        SlackForm::Slack => match (part, place) {
            (SlackPart::ChannelScopes, _) => "bot_token",
            (SlackPart::AppToken, _) => "app_token",
            (SlackPart::Member | SlackPart::DirectMessage, SlackPlace::DirectMessage) => {
                "slack.owners"
            }
            (SlackPart::BotToken | SlackPart::Channel, _)
            | (SlackPart::Member | SlackPart::DirectMessage, SlackPlace::Channel) => "slack",
        },
        SlackForm::Ways => match part {
            SlackPart::BotToken | SlackPart::ChannelScopes => "bot_token",
            SlackPart::AppToken => "app_token",
            SlackPart::Channel => "slack.channel",
            SlackPart::Member | SlackPart::DirectMessage => "slack.owners",
        },
    }
}

/// A Setup Slack check's refusal, under its key.
fn setup_refusal(slack: &SlackSetup, refusal: SlackRefusal) -> (&'static str, String) {
    (
        slack_refusal_key(SlackForm::Setup, refusal.part, slack.place),
        refusal.why,
    )
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepoSetup {
    pub base_branch: String,
    pub merge_by: MergeBy,
}

#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct GitHubSetup {
    /// None to use the token of the signed-in `gh`.
    pub token: Option<String>,
}

/// One Connect block, checked on its own before anything is saved.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "section",
    rename_all = "lowercase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SetupCheck {
    Github {
        token: Option<String>,
        base_branch: String,
    },
    Tracker {
        tracker: TrackerSetup,
        /// The GitHub token entered above, which GitHub Issues are read with.
        github_token: Option<String>,
    },
    Slack(SlackSetup),
}

/// What a passed check found, in one sentence the dashboard shows.
#[derive(Debug, Serialize, TS)]
pub struct SetupFound {
    pub found: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(tag = "runs", rename_all = "lowercase", deny_unknown_fields)]
pub enum RunRequest {
    Commands {
        setup: Option<String>,
        start: String,
        ready: Option<String>,
        #[serde(default = "default_port_count")]
        port_count: u32,
    },
    Nothing {
        #[serde(default = "default_port_count")]
        port_count: u32,
    },
}

/// The connections setup checks; each answers what it found, in one sentence the dashboard
/// shows, or why it failed.
pub trait SetupChecks: Send + Sync {
    fn tracker(
        &self,
        repo: &Path,
        tracker: &TrackerSetup,
        github: Option<&str>,
    ) -> Result<String, String>;
    fn slack(&self, slack: &SlackSetup) -> Result<String, SlackRefusal>;
    fn github(
        &self,
        repo: &Path,
        token: Option<&str>,
        base_branch: &str,
    ) -> Result<CheckedGitHub, String>;
}

/// What a passed GitHub check read: the connection Settings shows and the base fetch uses, and the
/// account of the checked token, which a save records so launches carry it without asking GitHub.
#[derive(Debug, Clone)]
pub struct CheckedGitHub {
    pub connection: GitHubConnection,
    pub identity: TokenAccount,
}

/// The account GitHub answered a passed check as, which pull requests are opened as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GitHubAccount {
    pub login: String,
    /// The signed-in `gh`'s token, not one the owner entered.
    pub from_gh: bool,
}

/// A passed GitHub check: the account GitHub answered as, and `origin`'s URL the check was made
/// for, the only destination the dashboard's own Git fetch reaches with the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubConnection {
    #[serde(flatten)]
    pub account: GitHubAccount,
    /// Empty in a record kept before the URL was.
    #[serde(default)]
    pub remote: String,
}

impl GitHubAccount {
    fn found(&self) -> String {
        if self.from_gh {
            format!("Using the token of your signed-in gh, as {}.", self.login)
        } else {
            format!("Signed in as {}.", self.login)
        }
    }
}

const GITHUB_ACCOUNT: &str = "github-account.json";

/// This folder's `origin` on GitHub, as `owner/name`.
pub(crate) fn origin(context: &Context) -> Option<String> {
    let url =
        ovenspring_daemon::worktree::git(&context.repo, &["remote", "get-url", "origin"]).ok()?;
    ovenspring_integrations::github::RepoId::from_remote(&url)
        .map(|id| format!("{}/{}", id.owner, id.name))
}

/// Keeps what a passed GitHub check found: the account for Settings to show, and the repository
/// the dashboard's base fetch may reach.
pub fn record_connection(store: &Store, connection: &GitHubConnection) -> Result<(), String> {
    store
        .write_record(GITHUB_ACCOUNT, connection)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Records the checked token's account, then stores `held` and the GitHub connection checked with
/// its token. The connection recorded before is removed before the credentials are written, so a
/// write that fails leaves no recorded destination beside a token not checked for it, whichever
/// write failed: the base fetch then waits for a save that passes.
pub(crate) fn save_connection(
    context: &Context,
    held: &Credentials,
    checked: &CheckedGitHub,
) -> Result<(), String> {
    forget_connection(context, checked)?;
    credentials::write(&context.credentials, held).map_err(|e| e.to_string())?;
    record_connection(&context.store, &checked.connection)
}

/// Records the checked token's account and removes the connection recorded before: what comes
/// before writing the credentials a GitHub check passed with, after which only
/// `record_connection` makes the new connection usable.
pub(crate) fn forget_connection(context: &Context, checked: &CheckedGitHub) -> Result<(), String> {
    checked
        .identity
        .record(&context.store)
        .map_err(|e| e.to_string())?;
    context
        .store
        .remove_record(GITHUB_ACCOUNT)
        .map_err(|e| e.to_string())
}

/// The GitHub check Connect and Settings run: the service check, then `origin`'s URL as
/// the factory's Git commands would take it, so no connection their first fetch refuses is
/// reported as passed or recorded.
pub(crate) fn check_github(
    context: &Context,
    token: Option<&str>,
    base_branch: &str,
) -> Result<CheckedGitHub, String> {
    let checked = context.checks.github(&context.repo, token, base_branch)?;
    worktree::usable_remote(&checked.connection.remote)?;
    Ok(checked)
}

fn connection(context: &Context) -> Option<GitHubConnection> {
    context.store.read_record(GITHUB_ACCOUNT).ok().flatten()
}

/// The account the last passed GitHub check answered as.
pub(crate) fn account(context: &Context) -> Option<GitHubAccount> {
    connection(context).map(|c| c.account)
}

/// The step setup is at, from what is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SetupStep {
    /// No configuration.
    Connect,
    /// `[app]` not settled.
    Run,
    /// No goal.
    Goal,
    Done,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    pub step: SetupStep,
    /// The repository's directory name, which the setup screen names.
    pub repository: String,
    /// This folder's `origin` on GitHub, as `owner/name`.
    pub origin: Option<String>,
    /// Why the configuration in the repository cannot be used, when it cannot.
    pub error: Option<String>,
    /// The manifests the owner creates the Slack app from, one per place.
    pub slack_manifests: SlackManifests,
    /// Where the saved configuration has the factory talk in Slack; none while Slack is not
    /// chosen or the configuration does not read.
    pub slack_place: Option<SlackPlace>,
    /// How the owner talks with the factory, once Connect has saved a configuration that reads.
    pub ways: Option<BTreeSet<Way>>,
    /// Where finding how the product runs stands, while that is the step.
    pub run: Option<SetupRun>,
}

/// Each place's Slack app manifest, as the JSON the owner pastes.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SlackManifests {
    pub channel: String,
    pub direct_message: String,
}

#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SetupRun {
    /// What the lead has said so far while it reads the repository.
    pub said: Vec<String>,
    /// Why the factory paused before the lead answered: its agent's own error.
    pub stopped: Option<String>,
    /// What the owner types after `@` to mention the factory in Slack, to resume it.
    pub mention: String,
    pub found: Option<RunCommandsOutput>,
    pub checking: bool,
    pub check: Option<RunCheck>,
}

/// Why setup saved nothing.
pub enum SetupRefused {
    /// The step is done already.
    Done,
    /// Field, block or `check` → why.
    Invalid(BTreeMap<String, String>),
    Failed(String),
}

pub(crate) enum AppRefused {
    /// Field or `check` → why.
    Invalid(BTreeMap<String, String>),
    Failed(String),
}

impl From<AppRefused> for SetupRefused {
    fn from(refused: AppRefused) -> Self {
        match refused {
            AppRefused::Invalid(errors) => SetupRefused::Invalid(errors),
            AppRefused::Failed(e) => SetupRefused::Failed(e),
        }
    }
}

pub(crate) fn state(context: &Context) -> Result<SetupState, DaemonError> {
    let file = context.repo.join(CONFIG_FILE);
    let loaded = file.exists().then(|| Config::load(&context.repo));
    let step = match &loaded {
        None => SetupStep::Connect,
        Some(Ok(c)) if !c.app.settled() => SetupStep::Run,
        Some(Ok(_)) if records::goal(&context.store)?.is_empty() => SetupStep::Goal,
        // A configuration that cannot be read is fixed in Settings or the file, as the banner says.
        Some(Ok(_) | Err(_)) => SetupStep::Done,
    };
    let run = match step {
        SetupStep::Run => Some(run_state(context)?),
        SetupStep::Connect | SetupStep::Goal | SetupStep::Done => None,
    };
    let saved = Config::read(&context.repo).ok();
    Ok(SetupState {
        step,
        repository: context
            .repo
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        origin: origin(context),
        error: loaded.and_then(Result::err).map(|e| e.to_string()),
        ways: saved.as_ref().map(|c| c.owner.ways.clone()),
        slack_manifests: SlackManifests {
            channel: pretty(&slack::channel_manifest()),
            direct_message: pretty(&slack::direct_message_manifest()),
        },
        slack_place: saved
            .as_ref()
            .and_then(Config::chosen_slack)
            .map(|slack| slack.place),
        run,
    })
}

fn pretty(manifest: &serde_json::Value) -> String {
    serde_json::to_string_pretty(manifest).unwrap_or_default()
}

fn run_state(context: &Context) -> Result<SetupRun, DaemonError> {
    let run = product_run::read(&context.store)?;
    let reading = run.found.is_none();
    let said = match (&run.item, reading) {
        (Some(item), true) => history::latest_messages(&context.store, item)?,
        (Some(_) | None, _) => Vec::new(),
    };
    // The lead's agent failed to run, and the factory paused on it: its own error.
    let stopped = match (&run.item, reading) {
        (Some(item), true) if records::pause_reason(&context.store)?.is_some() => {
            history::latest_failure(&context.store, item)?
        }
        (Some(_) | None, _) => None,
    };
    Ok(SetupRun {
        said,
        stopped,
        mention: ovenspring_daemon::prerequisites::mention(&context.store)?,
        checking: run.to_check().is_some(),
        found: run.found,
        check: run.check,
    })
}

/// Checks one Connect block; writes nothing.
pub(crate) fn check(
    context: &Context,
    block: &SetupCheck,
) -> Result<SetupFound, BTreeMap<String, String>> {
    let found = match block {
        SetupCheck::Github { token, base_branch } => {
            check_github(context, entered(token.as_deref()), base_branch.trim())
                .map(|c| c.connection.account.found())
                .map_err(|why| ("github", why))
        }
        SetupCheck::Tracker {
            tracker,
            github_token,
        } => context
            .checks
            .tracker(&context.repo, tracker, entered(github_token.as_deref()))
            .map_err(|why| ("tracker", why)),
        SetupCheck::Slack(slack) => slack
            .place()
            .and_then(|_| context.checks.slack(slack))
            .map_err(|refusal| setup_refusal(slack, refusal)),
    };
    found
        .map(|found| SetupFound { found })
        .map_err(|(key, why)| BTreeMap::from([(key.to_owned(), why)]))
}

/// Connect's save: checks every block again, then writes the credentials and the configuration.
pub(crate) fn save(context: &Context, request: &SetupRequest) -> Result<SetupState, SetupRefused> {
    if context.repo.join(CONFIG_FILE).exists() {
        return Err(SetupRefused::Done);
    }
    let misplaced_slack = match (request.ways.contains(&Way::Slack), &request.slack) {
        (true, None) => Some("Enter the Slack details."),
        (false, Some(_)) => Some("Slack is not chosen."),
        (true, Some(_)) | (false, None) => None,
    };
    if let Some(why) = misplaced_slack {
        return Err(SetupRefused::Invalid(BTreeMap::from([(
            "slack".to_owned(),
            why.to_owned(),
        )])));
    }
    let config = config_of(request);
    if let Err(ConfigError::Invalid { key, message, .. }) = config.check(&context.repo) {
        return Err(SetupRefused::Invalid(BTreeMap::from([(key, message)])));
    }
    let github = entered(request.github.token.as_deref());
    let connection = check_github(context, github, &request.repo.base_branch);
    let found = [
        ("github", connection.as_ref().err().cloned()),
        (
            "tracker",
            context
                .checks
                .tracker(&context.repo, &request.tracker, github)
                .err(),
        ),
    ];
    let slack_refused = request.slack.as_ref().and_then(|slack| {
        context
            .checks
            .slack(slack)
            .err()
            .map(|refusal| setup_refusal(slack, refusal))
    });
    let errors: BTreeMap<String, String> = found
        .into_iter()
        .filter_map(|(section, why)| why.map(|why| (section, why)))
        .chain(slack_refused)
        .map(|(key, why)| (key.to_owned(), why))
        .collect();
    let connection = match connection {
        Ok(connection) if errors.is_empty() => connection,
        _ => return Err(SetupRefused::Invalid(errors)),
    };
    write(context, request, &config, &connection).map_err(SetupRefused::Failed)?;
    state(context).map_err(|e| SetupRefused::Failed(e.to_string()))
}

/// Run the product's save: `[app]` as the owner settles it, after starting changed commands once.
pub(crate) fn save_run(context: &Context, request: RunRequest) -> Result<SetupState, SetupRefused> {
    let mut config =
        Config::load(&context.repo).map_err(|e| SetupRefused::Failed(e.to_string()))?;
    if config.app.settled() {
        return Err(SetupRefused::Done);
    }
    let found =
        product_run::read(&context.store).map_err(|e| SetupRefused::Failed(e.to_string()))?;
    let started = found
        .found
        .as_ref()
        .and_then(product_run::commands_of)
        .filter(|_| matches!(found.check, Some(RunCheck::Started { .. })));
    config.app = settle_app(context, &config, request, started.as_ref())?;
    write_config(&context.repo, &config).map_err(SetupRefused::Failed)?;
    state(context).map_err(|e| SetupRefused::Failed(e.to_string()))
}

/// `[app]` from the owner's answer. Commands are started once in the base branch's worktree,
/// unless `started` holds the same ones, whatever its port count; they are refused under `check`
/// when the product did not answer, and under `request` when the base could not be fetched, which
/// the owner fixes (a changed `origin`, a missing token or connection, an unreachable GitHub).
pub(crate) fn settle_app(
    context: &Context,
    config: &Config,
    request: RunRequest,
    started: Option<&AppConfig>,
) -> Result<AppConfig, AppRefused> {
    let (RunRequest::Commands { port_count, .. } | RunRequest::Nothing { port_count }) = request;
    check_port_count(port_count)
        .map_err(|why| AppRefused::Invalid(BTreeMap::from([(PORT_COUNT_KEY.to_owned(), why)])))?;
    let (setup, start, ready) = match request {
        RunRequest::Nothing { .. } => {
            return Ok(AppConfig {
                nothing_to_run: true,
                port_count,
                ..AppConfig::default()
            });
        }
        RunRequest::Commands {
            setup,
            start,
            ready,
            ..
        } => (setup, start, ready),
    };
    let Some(start) = entered(Some(&start)).map(str::to_owned) else {
        return Err(AppRefused::Invalid(BTreeMap::from([(
            "start".to_owned(),
            "Enter the command that starts the product.".to_owned(),
        )])));
    };
    let app = AppConfig {
        setup: entered(setup.as_deref()).map(str::to_owned),
        start: Some(start),
        ready: entered(ready.as_deref()).map(str::to_owned),
        nothing_to_run: false,
        port_count,
    };
    if started.is_some_and(|started| commands(started) == commands(&app)) {
        return Ok(app);
    }
    fetch_base(context, &config.repo.base_branch)
        .map_err(|why| AppRefused::Invalid(BTreeMap::from([("request".to_owned(), why)])))?;
    let base = worktree::ensure_detached(
        &context.repo,
        &context.store,
        worktree::BASE,
        &config.repo.base_branch,
    )
    .map_err(|e| AppRefused::Failed(e.to_string()))?;
    match product_run::check(context.store.root(), &base, &app) {
        RunCheck::Started { .. } => Ok(app),
        RunCheck::Failed { output } => Err(AppRefused::Invalid(BTreeMap::from([(
            "check".to_owned(),
            output,
        )]))),
    }
}

/// Fetches `base` from `origin` with the GitHub token the factory pushes with, before the daemon
/// that holds its connection may run. Only the repository the last passed GitHub check was made
/// for is reached: an `origin` changed since is refused before any contact.
fn fetch_base(context: &Context, base: &str) -> Result<(), String> {
    let url = connection(context)
        .map(|c| c.remote)
        .filter(|remote| !remote.is_empty())
        .ok_or(
            "The repository the GitHub connection was checked for is not recorded; \
             check it again in Settings › GitHub and issue tracker.",
        )?;
    let stored = credentials::read(&context.credentials).map_err(|e| e.to_string())?;
    let token = ovenspring_integrations::github::selected_token(stored.github.token)
        .ok_or("No GitHub token is set up to fetch the base branch with.")?;
    let remote = ovenspring_integrations::github::GitRemote {
        url: &url,
        token: &token,
    };
    worktree::git_remote(&context.repo, &remote, &["fetch", "-q", "origin", base])
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// What starts the product, without the blanks a save drops.
fn commands(app: &AppConfig) -> [Option<&str>; 3] {
    [&app.setup, &app.start, &app.ready].map(|command| entered(command.as_deref()))
}

/// A value the owner typed, or `None` when the field was left empty.
fn entered(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

fn config_of(request: &SetupRequest) -> Config {
    let (kind, team) = match &request.tracker {
        TrackerSetup::Linear { team, .. } => (TrackerKind::Linear, Some(team.trim().to_owned())),
        TrackerSetup::Github => (TrackerKind::Github, None),
    };
    Config {
        repo: RepoConfig {
            base_branch: request.repo.base_branch.trim().to_owned(),
        },
        merge: MergeConfig {
            by: request.repo.merge_by,
        },
        tracker: TrackerConfig {
            kind,
            team,
            filter: None,
            depth: request.depth,
        },
        owner: OwnerConfig {
            ways: request.ways.iter().copied().collect(),
        },
        slack: request.slack.as_ref().map(|slack| SlackConfig {
            place: slack.place,
            channel: match slack.place {
                SlackPlace::Channel => entered(slack.channel.as_deref()).map(str::to_owned),
                SlackPlace::DirectMessage => None,
            },
            owners: vec![slack.owner.trim().to_owned()],
        }),
        held: BTreeMap::new(),
        person_reviews: BTreeMap::new(),
        agreements: ovenspring_core::config::AgreementsConfig::default(),
        knowledge: ovenspring_core::config::KnowledgeConfig::default(),
        notices: ovenspring_core::config::NoticesConfig::default(),
        agents: ovenspring_core::config::AgentsConfig::default(),
        roles: Roles::all_on(request.cli),
        app: AppConfig::default(),
        guard: ovenspring_core::config::GuardConfig::default(),
        review: ovenspring_core::config::ReviewConfig::default(),
        limits: ovenspring_core::config::Limits::default(),
    }
}

/// Writes the credentials and the connection checked with them, and the configuration last: the
/// daemon starts once the configuration exists, by which time everything it reads is in place.
fn write(
    context: &Context,
    request: &SetupRequest,
    config: &Config,
    checked: &CheckedGitHub,
) -> Result<(), String> {
    let held = Credentials {
        slack: request
            .slack
            .as_ref()
            .map(|slack| credentials::Slack {
                bot_token: Some(slack.bot_token.trim().to_owned()),
                app_token: Some(slack.app_token.trim().to_owned()),
            })
            .unwrap_or_default(),
        linear: credentials::Linear {
            api_key: match &request.tracker {
                TrackerSetup::Linear { api_key, .. } => Some(api_key.trim().to_owned()),
                TrackerSetup::Github => None,
            },
        },
        github: credentials::GitHub {
            token: entered(request.github.token.as_deref()).map(str::to_owned),
        },
    };
    save_connection(context, &held, checked)?;
    let dir = context.repo.join(".ovenspring");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    write_config(&context.repo, config)
}

/// Replaces `.ovenspring/config.toml` in one step, so the running factory never reads half a file.
pub(crate) fn write_config(repo: &Path, config: &Config) -> Result<(), String> {
    let text = config.to_toml().map_err(|e| e.to_string())?;
    let file = repo.join(CONFIG_FILE);
    let draft = file.with_extension("toml.saving");
    std::fs::write(&draft, text)
        .and_then(|()| std::fs::rename(&draft, &file))
        .map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{RefusedChecks, configured};
    use ovenspring_integrations::github::{Account, GitRemote};
    use std::net::TcpListener;
    use std::sync::Arc;

    /// GitHub and the tracker pass; each Slack check is recorded and passes, or refuses `refuses`.
    #[derive(Default)]
    struct PassingChecks {
        slack: std::sync::Mutex<Vec<SlackSetup>>,
        refuses: Option<SlackPart>,
    }

    impl SetupChecks for PassingChecks {
        fn tracker(&self, _: &Path, _: &TrackerSetup, _: Option<&str>) -> Result<String, String> {
            Ok("Linear team ACME".into())
        }

        fn slack(&self, slack: &SlackSetup) -> Result<String, SlackRefusal> {
            self.slack.lock().unwrap().push(slack.clone());
            match self.refuses {
                Some(part) => Err(SlackRefusal {
                    part,
                    why: format!("Slack refused the {part:?}"),
                }),
                None => Ok("Slack channel #factory".into()),
            }
        }

        fn github(&self, _: &Path, token: Option<&str>, _: &str) -> Result<CheckedGitHub, String> {
            let remote = "https://github.com/acme/storefront.git";
            let account = Account {
                login: "owner".into(),
                id: 1,
            };
            Ok(CheckedGitHub {
                connection: GitHubConnection {
                    account: GitHubAccount {
                        login: account.login.clone(),
                        from_gh: false,
                    },
                    remote: remote.into(),
                },
                identity: TokenAccount::new(
                    GitRemote {
                        url: remote,
                        token: token.unwrap_or("gh-token"),
                    },
                    &account,
                ),
            })
        }
    }

    /// A repository Connect has not saved yet, its services checked by `checks`.
    fn unconfigured(temp: &Path, checks: Arc<PassingChecks>) -> Context {
        let context = configured(temp, checks);
        std::fs::remove_file(context.repo.join(CONFIG_FILE)).unwrap();
        context
    }

    fn request(ways: &serde_json::Value, slack: &serde_json::Value) -> SetupRequest {
        serde_json::from_value(serde_json::json!({
            "cli": "claude",
            "tracker": {"kind": "linear", "team": "ACME", "apiKey": "lin_api-key"},
            "depth": 1,
            "ways": ways,
            "slack": slack,
            "repo": {"baseBranch": "main", "mergeBy": "factory"},
            "github": {"token": null},
        }))
        .unwrap()
    }

    fn slack_details() -> serde_json::Value {
        serde_json::json!({"botToken": " xoxb-bot ", "appToken": " xapp-app ",
                           "channel": " C0123456789 ", "owner": " U0123456789 "})
    }

    #[test]
    fn connect_saved_with_only_the_session_writes_no_slack_and_checks_no_slack() {
        let temp = tempfile::tempdir().unwrap();
        let checks = Arc::new(PassingChecks::default());
        let context = unconfigured(temp.path(), checks.clone());

        let Ok(saved) = save(
            &context,
            &request(&serde_json::json!(["session"]), &serde_json::Value::Null),
        ) else {
            panic!("a session-only Connect should save");
        };

        let text = std::fs::read_to_string(context.repo.join(CONFIG_FILE)).unwrap();
        assert!(text.contains("[owner]\nways = [\"session\"]"), "{text}");
        assert!(!text.contains("[slack]"), "{text}");
        let config = Config::read(&context.repo).unwrap();
        assert_eq!(config.slack, None);
        assert_eq!(
            credentials::read(&context.credentials).unwrap().slack,
            credentials::Slack::default()
        );
        assert!(checks.slack.lock().unwrap().is_empty(), "no Slack check");
        assert_eq!(saved.ways, Some(BTreeSet::from([Way::Session])));
    }

    #[test]
    fn connect_saved_with_slack_checks_and_writes_it_with_the_chosen_ways() {
        let temp = tempfile::tempdir().unwrap();
        let checks = Arc::new(PassingChecks::default());
        let context = unconfigured(temp.path(), checks.clone());

        let Ok(saved) = save(
            &context,
            &request(&serde_json::json!(["slack", "session"]), &slack_details()),
        ) else {
            panic!("a Connect with Slack should save");
        };

        let checked = checks.slack.lock().unwrap().clone();
        assert_eq!(checked.len(), 1, "one Slack check");
        assert_eq!(
            checked[0].channel.as_deref(),
            Some(" C0123456789 "),
            "checked as entered"
        );
        let config = Config::read(&context.repo).unwrap();
        assert_eq!(
            config.owner.ways,
            BTreeSet::from([Way::Slack, Way::Session])
        );
        assert_eq!(
            config.chosen_slack(),
            Some(&SlackConfig {
                place: SlackPlace::Channel,
                channel: Some("C0123456789".into()),
                owners: vec!["U0123456789".into()],
            })
        );
        assert_eq!(
            credentials::read(&context.credentials).unwrap().slack,
            credentials::Slack {
                bot_token: Some("xoxb-bot".into()),
                app_token: Some("xapp-app".into()),
            }
        );
        assert_eq!(saved.ways, Some(config.owner.ways));
    }

    fn direct_message_details() -> serde_json::Value {
        serde_json::json!({"botToken": " xoxb-bot ", "appToken": " xapp-app ",
                           "place": "direct-message", "channel": null, "owner": " U0123456789 "})
    }

    const EVERY_PART: [SlackPart; 6] = [
        SlackPart::BotToken,
        SlackPart::AppToken,
        SlackPart::Channel,
        SlackPart::Member,
        SlackPart::DirectMessage,
        SlackPart::ChannelScopes,
    ];

    #[test]
    fn connect_saved_with_a_direct_message_writes_its_one_member_no_channel_and_both_tokens() {
        let temp = tempfile::tempdir().unwrap();
        let checks = Arc::new(PassingChecks::default());
        let context = unconfigured(temp.path(), checks.clone());

        let Ok(saved) = save(
            &context,
            &request(&serde_json::json!(["slack"]), &direct_message_details()),
        ) else {
            panic!("a Connect with a direct message should save");
        };

        let checked = checks.slack.lock().unwrap().clone();
        let [slack] = &checked[..] else {
            panic!("one Slack check, got {}", checked.len());
        };
        assert_eq!(
            slack.place().unwrap(),
            Place::DirectMessage("U0123456789".into()),
            "checked for the direct message"
        );
        let text = std::fs::read_to_string(context.repo.join(CONFIG_FILE)).unwrap();
        assert!(text.contains("place = \"direct-message\""), "{text}");
        assert_eq!(
            Config::read(&context.repo).unwrap().chosen_slack(),
            Some(&SlackConfig {
                place: SlackPlace::DirectMessage,
                channel: None,
                owners: vec!["U0123456789".into()],
            })
        );
        assert_eq!(
            credentials::read(&context.credentials).unwrap().slack,
            credentials::Slack {
                bot_token: Some("xoxb-bot".into()),
                app_token: Some("xapp-app".into()),
            }
        );
        assert_eq!(saved.slack_place, Some(SlackPlace::DirectMessage));
    }

    #[test]
    fn a_setup_slack_check_answers_channel_scopes_under_the_bot_token_and_the_rest_under_slack() {
        let channel = serde_json::json!({"section": "slack", "botToken": "xoxb-bot",
            "appToken": "xapp-app", "place": "channel", "channel": "C0123456789",
            "owner": "U0123456789"});
        let direct_message = serde_json::json!({"section": "slack", "botToken": "xoxb-bot",
            "appToken": "xapp-app", "place": "direct-message", "channel": null,
            "owner": "U0123456789"});
        for (payload, place) in [
            (&channel, Place::Channel("C0123456789".into())),
            (&direct_message, Place::DirectMessage("U0123456789".into())),
        ] {
            for part in EVERY_PART {
                let temp = tempfile::tempdir().unwrap();
                let checks = Arc::new(PassingChecks {
                    refuses: Some(part),
                    ..PassingChecks::default()
                });
                let context = unconfigured(temp.path(), checks.clone());
                let block: SetupCheck = serde_json::from_value(payload.clone()).unwrap();

                let Err(errors) = check(&context, &block) else {
                    panic!("a refused {part:?} should fail the check");
                };

                let key = match part {
                    SlackPart::ChannelScopes => "bot_token",
                    SlackPart::BotToken
                    | SlackPart::AppToken
                    | SlackPart::Channel
                    | SlackPart::Member
                    | SlackPart::DirectMessage => "slack",
                };
                assert_eq!(
                    errors,
                    BTreeMap::from([(key.to_owned(), format!("Slack refused the {part:?}"))]),
                    "{part:?} in {place:?}"
                );
                let checked = checks.slack.lock().unwrap().clone();
                assert_eq!(
                    checked
                        .iter()
                        .map(|s| s.place().unwrap())
                        .collect::<Vec<_>>(),
                    std::slice::from_ref(&place),
                    "the check ran for the drafted place"
                );
            }
        }
    }

    #[test]
    fn a_setup_slack_check_of_a_channel_with_no_channel_is_refused_before_contacting_slack() {
        let temp = tempfile::tempdir().unwrap();
        let checks = Arc::new(PassingChecks::default());
        let context = unconfigured(temp.path(), checks.clone());
        let block: SetupCheck = serde_json::from_value(serde_json::json!({"section": "slack",
            "botToken": "xoxb-bot", "appToken": "xapp-app", "place": "channel", "channel": null,
            "owner": "U0123456789"}))
        .unwrap();

        let Err(errors) = check(&context, &block) else {
            panic!("a channel with no channel ID should be refused");
        };

        assert_eq!(
            errors,
            BTreeMap::from([("slack".to_owned(), "Enter the Slack channel ID.".to_owned())])
        );
        assert!(
            checks.slack.lock().unwrap().is_empty(),
            "Slack not contacted"
        );
    }

    #[test]
    fn connect_refused_for_a_direct_message_token_s_channel_scopes_saves_nothing_and_names_the_bot_token()
     {
        let temp = tempfile::tempdir().unwrap();
        let checks = Arc::new(PassingChecks {
            refuses: Some(SlackPart::ChannelScopes),
            ..PassingChecks::default()
        });
        let context = unconfigured(temp.path(), checks);

        let Err(SetupRefused::Invalid(errors)) = save(
            &context,
            &request(&serde_json::json!(["slack"]), &direct_message_details()),
        ) else {
            panic!("a refused Slack check should save nothing");
        };

        assert_eq!(
            errors,
            BTreeMap::from([(
                "bot_token".to_owned(),
                "Slack refused the ChannelScopes".to_owned()
            )])
        );
        assert!(!context.repo.join(CONFIG_FILE).exists());
    }

    #[test]
    fn connect_with_a_sub_issue_depth_of_0_saves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let context = unconfigured(temp.path(), Arc::new(PassingChecks::default()));
        let mut zero = request(&serde_json::json!(["session"]), &serde_json::Value::Null);
        zero.depth = 0;

        let Err(SetupRefused::Invalid(errors)) = save(&context, &zero) else {
            panic!("refused as invalid");
        };

        assert_eq!(
            errors,
            BTreeMap::from([("tracker.depth".to_owned(), "Enter 1 or more.".to_owned())])
        );
        assert!(!context.repo.join(CONFIG_FILE).exists());
        assert!(!context.credentials.exists());
    }

    #[test]
    fn connect_without_a_way_or_with_slack_details_against_the_choice_saves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let checks = Arc::new(PassingChecks::default());
        let context = unconfigured(temp.path(), checks.clone());
        let one = |key: &str, why: &str| BTreeMap::from([(key.to_owned(), why.to_owned())]);

        for (ways, slack, refused) in [
            (
                serde_json::json!([]),
                serde_json::Value::Null,
                one(
                    "owner.ways",
                    "Choose Slack, your coding agent session, or both.",
                ),
            ),
            (
                serde_json::json!(["slack"]),
                serde_json::Value::Null,
                one("slack", "Enter the Slack details."),
            ),
            (
                serde_json::json!(["session"]),
                slack_details(),
                one("slack", "Slack is not chosen."),
            ),
        ] {
            let Err(SetupRefused::Invalid(errors)) = save(&context, &request(&ways, &slack)) else {
                panic!("refused as invalid");
            };

            assert_eq!(errors, refused);
        }
        assert!(!context.repo.join(CONFIG_FILE).exists());
        assert!(!context.credentials.exists());
        assert!(checks.slack.lock().unwrap().is_empty());
    }

    #[test]
    fn run_product_fails_before_contacting_origin_without_a_recorded_github_connection() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RefusedChecks));
        let repo = &context.repo;
        assert!(
            std::process::Command::new("git")
                .args(["init", "-q", "-b", "main"])
                .current_dir(repo)
                .status()
                .unwrap()
                .success()
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let remote = format!("http://{}/origin.git", listener.local_addr().unwrap());
        assert!(
            std::process::Command::new("git")
                .args(["remote", "add", "origin", &remote])
                .current_dir(repo)
                .status()
                .unwrap()
                .success()
        );
        let error = fetch_base(&context, "main").unwrap_err();

        assert!(error.contains("not recorded"), "{error}");
        assert!(
            matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock),
            "the origin received no request"
        );
    }
}
