//! Settings after setup: each section of
//! `.ovenspring/config.toml` is saved on its own, and the running factory reads the file again
//! for its next launch. Credentials are only ever written; they are read back as whether each is
//! set.

use std::collections::BTreeMap;

use ovenspring_agents::{assets, mcp};
use ovenspring_core::config::{
    AgentsConfig, Cli, Config, ConfigError, GuardConfig, Limits, MergeBy, NoticesConfig,
    OwnerSessionConfig, ReviewConfig, Role, TrackerKind,
};
use ovenspring_core::output::Approval;
use ovenspring_store::Store;
use ovenspring_store::credentials::{self, Credentials};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::Context;
use crate::setup::{
    AppRefused, GitHubConnection, RunRequest, SlackSetup, TrackerSetup, settle_app, write_config,
};

/// Why a save did not happen.
pub(crate) enum Refusal {
    /// The repository has no usable configuration to change; setup or the file is to be fixed.
    Unconfigured(String),
    /// Field or section → why, for the owner to correct.
    Invalid(BTreeMap<String, String>),
    Failed(String),
}

/// The settings as the dashboard shows them: the configuration file's contents, which
/// credentials are held, and the MCP servers the owner can allow.
#[derive(Debug, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub config: Config,
    /// Why the factory cannot use the configuration as it is; a save that corrects it applies.
    pub problem: Option<String>,
    /// What no agent runs, whatever the owner sets.
    pub always_denied: Vec<ovenspring_agents::guard::Shown>,
    pub held: Vec<HeldCredential>,
    pub mcp: Vec<mcp::Available>,
    /// This folder's `origin` on GitHub, as `owner/name`.
    pub repository: Option<String>,
    /// The account the last passed GitHub check answered as.
    pub github_account: Option<crate::setup::GitHubAccount>,
}

/// A credential the factory holds, by its last four characters: enough for the owner to tell which
/// one it is, too few to use. The value itself is never read back.
#[derive(Debug, Serialize, TS)]
pub struct HeldCredential {
    pub credential: Credential,
    pub ending: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Credential {
    SlackBotToken,
    SlackAppToken,
    LinearApiKey,
    GithubToken,
}

const PENDING_CONNECTIONS: &str = "connection-save-state.json";

/// Connections whose settings and credentials could not be proven to belong together after an
/// interrupted settings save.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct PendingConnections {
    slack: bool,
    tracker: bool,
}

impl PendingConnections {
    pub fn slack(&self) -> bool {
        self.slack
    }

    pub fn tracker(&self) -> bool {
        self.tracker
    }

    pub fn all() -> Self {
        Self {
            slack: true,
            tracker: true,
        }
    }

    fn with(mut self, connection: PendingConnection, pending: bool) -> Self {
        match connection {
            PendingConnection::Slack => self.slack = pending,
            PendingConnection::Tracker => self.tracker = pending,
        }
        self
    }

    fn write(self, store: &Store) -> Result<(), String> {
        if self.slack || self.tracker {
            store.write_record(PENDING_CONNECTIONS, &self).map(drop)
        } else {
            store.remove_record(PENDING_CONNECTIONS)
        }
        .map_err(|e| e.to_string())
    }
}

#[derive(Clone, Copy)]
enum PendingConnection {
    Slack,
    Tracker,
}

/// Reads which connection settings need an owner save before they can be used after a restart.
pub fn pending_connections(store: &Store) -> Result<PendingConnections, String> {
    store
        .read_record(PENDING_CONNECTIONS)
        .map(Option::unwrap_or_default)
        .map_err(|e| e.to_string())
}

pub(crate) fn state(context: &Context) -> Result<Settings, Refusal> {
    // Only a file that does not parse is left to the file; values the factory refuses are shown
    // with why, so a save can correct them.
    let config = Config::read(&context.repo).map_err(|e| Refusal::Unconfigured(e.to_string()))?;
    let problem = config.check(&context.repo).err().map(|e| e.to_string());
    let held =
        credentials::read(&context.credentials).map_err(|e| Refusal::Failed(e.to_string()))?;
    Ok(Settings {
        config,
        problem,
        always_denied: ovenspring_agents::guard::ALWAYS_DENIED
            .iter()
            .map(|d| d.shown)
            .collect(),
        held: [
            (Credential::SlackBotToken, &held.slack.bot_token),
            (Credential::SlackAppToken, &held.slack.app_token),
            (Credential::LinearApiKey, &held.linear.api_key),
            (Credential::GithubToken, &held.github.token),
        ]
        .into_iter()
        .filter_map(|(credential, value)| {
            value.as_deref().map(|value| HeldCredential {
                credential,
                ending: last_four(value).to_owned(),
            })
        })
        .collect(),
        repository: crate::setup::origin(context),
        github_account: crate::setup::account(context),
        mcp: mcp::available(&mcp::Sources {
            repo: &context.repo,
            home: &context.home,
            codex_home: &context.codex_home,
        }),
    })
}

fn last_four(value: &str) -> &str {
    value
        .char_indices()
        .rev()
        .nth(3)
        .map_or(value, |(at, _)| &value[at..])
}

/// The repository skills one agent CLI loads: where it looks and what it finds there.
#[derive(Debug, Serialize, TS)]
pub struct CliSkills {
    pub dirs: Vec<String>,
    pub skills: Vec<assets::SkillInfo>,
}

#[derive(Debug, Serialize, TS)]
pub struct Skills {
    pub claude: CliSkills,
    pub codex: CliSkills,
    pub opencode: CliSkills,
    pub agy: CliSkills,
}

pub(crate) fn skills(context: &Context) -> std::io::Result<Skills> {
    let of = |cli: Cli| -> std::io::Result<CliSkills> {
        let mut skills = assets::repo_skills(&context.repo, cli.skill_dirs())?;
        skills.retain(|s| !cli.omits_skill(&context.repo, &s.name));
        Ok(CliSkills {
            dirs: cli.skill_dirs().iter().map(|d| (*d).to_owned()).collect(),
            skills,
        })
    };
    Ok(Skills {
        claude: of(Cli::Claude)?,
        codex: of(Cli::Codex)?,
        opencode: of(Cli::Opencode)?,
        agy: of(Cli::Agy)?,
    })
}

/// The sections saved on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum SettingsSection {
    General,
    Agents,
    Roles,
    Tracker,
    Slack,
    Limits,
    App,
    Guard,
    Review,
    Notices,
    OwnerSession,
}

/// `general`: the base branch, who merges, what is held by path, and GitHub's token.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GeneralSection {
    base_branch: String,
    merge_by: MergeBy,
    /// Category → path patterns; a category left out is not held.
    held: BTreeMap<Approval, Vec<String>>,
    /// The owner's name for each kind of change a person reviews → the words that describe it.
    person_reviews: BTreeMap<String, String>,
    /// The folder the working agreements are kept in, relative to the repository's root.
    agreements_path: String,
    /// The folder the factory keeps its knowledge in, relative to the repository's root.
    knowledge_path: String,
    /// Empty to keep the token already held, or to use the signed-in `gh`.
    github_token: Option<String>,
}

/// `roles`: one role's agent.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoleSection {
    role: Role,
    cli: Cli,
    model: Option<String>,
    effort: Option<String>,
    skills: Vec<String>,
    append: String,
}

/// `tracker`: where the issues are, Linear's key, and the command that filters issues.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrackerSection {
    kind: TrackerKind,
    team: Option<String>,
    /// The filter command; empty for no filter.
    filter: Option<String>,
    /// How many levels of sub-issues intake goes down; 1 takes each top issue as one piece of work.
    depth: u32,
    /// Empty to keep the key already held.
    api_key: Option<String>,
}

/// `slack`: the channel, who the factory answers, and the tokens.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlackSection {
    channel: String,
    owners: Vec<String>,
    /// Empty to keep the token already held.
    bot_token: Option<String>,
    /// Empty to keep the token already held.
    app_token: Option<String>,
}

fn parse<T: serde::de::DeserializeOwned>(body: Value) -> Result<T, Refusal> {
    serde_json::from_value(body)
        .map_err(|e| Refusal::Invalid(BTreeMap::from([("request".to_owned(), e.to_string())])))
}

/// A value the owner typed, or `None` when the field was left empty.
fn entered(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// The lines the owner typed, without blank ones.
fn lines(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .collect()
}

/// Applies the `general` section to `config`; returns the GitHub token entered, if any.
fn apply_general(config: &mut Config, general: GeneralSection) -> Option<String> {
    general
        .base_branch
        .trim()
        .clone_into(&mut config.repo.base_branch);
    config.merge.by = general.merge_by;
    config.held = general
        .held
        .into_iter()
        .map(|(category, paths)| {
            let paths = paths
                .into_iter()
                .map(|p| p.trim().to_owned())
                .filter(|p| !p.is_empty())
                .collect();
            (category, ovenspring_core::config::HeldCategory { paths })
        })
        .collect();
    config.person_reviews = general
        .person_reviews
        .into_iter()
        .map(|(name, words)| (name.trim().to_owned(), words.trim().to_owned()))
        .collect();
    for (folder, path) in [
        (&general.agreements_path, &mut config.agreements.path),
        (&general.knowledge_path, &mut config.knowledge.path),
    ] {
        folder.trim().trim_end_matches('/').clone_into(path);
    }
    entered(general.github_token)
}

/// Saves `section` from `body`, checking a changed connection before anything is written.
pub(crate) fn save(
    context: &Context,
    section: SettingsSection,
    body: Value,
) -> Result<Settings, Refusal> {
    let mut config =
        Config::read(&context.repo).map_err(|e| Refusal::Unconfigured(e.to_string()))?;
    let mut held =
        credentials::read(&context.credentials).map_err(|e| Refusal::Failed(e.to_string()))?;
    let before = held.clone();
    match section {
        SettingsSection::General => {
            let general: GeneralSection = parse(body)?;
            if let Some(token) = apply_general(&mut config, general) {
                held.github.token = Some(token);
            }
        }
        SettingsSection::Agents => config.agents = parse::<AgentsConfig>(body)?,
        SettingsSection::Roles => {
            let r: RoleSection = parse(body)?;
            let role = config.roles.get_mut(r.role);
            role.cli = r.cli;
            role.model = entered(r.model);
            role.effort = entered(r.effort);
            role.skills = r.skills;
            r.append.trim().clone_into(&mut role.append);
        }
        SettingsSection::Tracker => {
            let t: TrackerSection = parse(body)?;
            config.tracker.kind = t.kind;
            config.tracker.team = entered(t.team).filter(|_| t.kind == TrackerKind::Linear);
            config.tracker.filter = entered(t.filter);
            config.tracker.depth = t.depth;
            if let Some(key) = entered(t.api_key) {
                held.linear.api_key = Some(key);
            }
        }
        SettingsSection::Slack => {
            let s: SlackSection = parse(body)?;
            s.channel.trim().clone_into(&mut config.slack.channel);
            config.slack.owners = s
                .owners
                .iter()
                .map(|o| o.trim().to_owned())
                .filter(|o| !o.is_empty())
                .collect();
            if let Some(token) = entered(s.bot_token) {
                held.slack.bot_token = Some(token);
            }
            if let Some(token) = entered(s.app_token) {
                held.slack.app_token = Some(token);
            }
        }
        SettingsSection::Limits => config.limits = parse::<Limits>(body)?,
        SettingsSection::App => {
            // Commands as they are now ran before; changed ones are started once first.
            let current = config.app.start.is_some().then(|| config.app.clone());
            config.app = settle_app(
                context,
                &config,
                parse::<RunRequest>(body)?,
                current.as_ref(),
            )
            .map_err(|refused| match refused {
                AppRefused::Invalid(errors) => Refusal::Invalid(errors),
                AppRefused::Failed(e) => Refusal::Failed(e),
            })?;
        }
        SettingsSection::Guard => config.guard.deny = lines(parse::<GuardConfig>(body)?.deny),
        SettingsSection::Review => config.review.bots = lines(parse::<ReviewConfig>(body)?.bots),
        SettingsSection::Notices => config.notices = parse::<NoticesConfig>(body)?,
        SettingsSection::OwnerSession => {
            config.owner_session = parse::<OwnerSessionConfig>(body)?;
        }
    }
    if let Err(ConfigError::Invalid { key, message, .. }) = config.check(&context.repo) {
        return Err(Refusal::Invalid(BTreeMap::from([(key, message)])));
    }
    let connection = check_connection(context, section, &config, &held)?;
    let pending_connection = match section {
        SettingsSection::Slack => Some(PendingConnection::Slack),
        SettingsSection::Tracker => Some(PendingConnection::Tracker),
        SettingsSection::General
        | SettingsSection::Agents
        | SettingsSection::Roles
        | SettingsSection::Limits
        | SettingsSection::App
        | SettingsSection::Guard
        | SettingsSection::Review
        | SettingsSection::Notices
        | SettingsSection::OwnerSession => None,
    };
    if let Some(pair) = pending_connection {
        let changed = (held != before).then_some((&before, &held));
        save_pair(context, pair, &config, changed).map_err(Refusal::Failed)?;
    } else {
        if let Some(github) = connection {
            crate::setup::save_connection(context, &held, &github).map_err(Refusal::Failed)?;
        }
        write_config(&context.repo, &config).map_err(Refusal::Failed)?;
    }
    state(context)
}

/// Under the writer lock, keep a two-file update pending until the verified pair is on disk.
fn save_pair(
    context: &Context,
    pair: PendingConnection,
    config: &Config,
    changed: Option<(&Credentials, &Credentials)>,
) -> Result<(), String> {
    let previous =
        pending_connections(&context.store).unwrap_or_else(|_| PendingConnections::all());
    let verified = previous.with(pair, false);
    let Some((old, next)) = changed else {
        write_config(&context.repo, config)?;
        if verified != previous {
            verified.write(&context.store)?;
        }
        return Ok(());
    };
    previous.with(pair, true).write(&context.store)?;
    if let Err(e) = credentials::write(&context.credentials, next) {
        previous.write(&context.store)?;
        return Err(e.to_string());
    }
    if let Err(error) = write_config(&context.repo, config) {
        credentials::write(&context.credentials, old)
            .map_err(|e| format!("{error}; restoring the previous credentials failed: {e}"))?;
        previous.write(&context.store)?;
        return Err(error);
    }
    verified.write(&context.store)
}

/// The general, tracker and Slack sections connect the factory to a service: they are checked the
/// way setup checks them, so a wrong token, base branch, key or channel is refused instead of saved.
/// Returns the GitHub connection a general save passed, for the save to record.
fn check_connection(
    context: &Context,
    section: SettingsSection,
    config: &Config,
    held: &Credentials,
) -> Result<Option<GitHubConnection>, Refusal> {
    let missing = |field: &str, what: &str| {
        Refusal::Invalid(BTreeMap::from([(
            field.to_owned(),
            format!("Enter the {what}."),
        )]))
    };
    let result = match section {
        SettingsSection::General => crate::setup::check_github(
            context,
            held.github.token.as_deref(),
            &config.repo.base_branch,
        )
        .map(Some),
        SettingsSection::Tracker => {
            let tracker = match config.tracker.kind {
                TrackerKind::Linear => TrackerSetup::Linear {
                    team: config.tracker.team.clone().unwrap_or_default(),
                    api_key: held
                        .linear
                        .api_key
                        .clone()
                        .ok_or_else(|| missing("api_key", "Linear API key"))?,
                },
                TrackerKind::Github => TrackerSetup::Github,
            };
            context
                .checks
                .tracker(&context.repo, &tracker, held.github.token.as_deref())
                .map(|_| None)
        }
        SettingsSection::Slack => {
            let slack = SlackSetup {
                bot_token: held
                    .slack
                    .bot_token
                    .clone()
                    .ok_or_else(|| missing("bot_token", "bot token"))?,
                app_token: held
                    .slack
                    .app_token
                    .clone()
                    .ok_or_else(|| missing("app_token", "app-level token"))?,
                channel: config.slack.channel.clone(),
                owner: config.slack.owners.first().cloned().unwrap_or_default(),
            };
            context.checks.slack(&slack).map(|_| None)
        }
        SettingsSection::Agents
        | SettingsSection::Roles
        | SettingsSection::Limits
        | SettingsSection::App
        | SettingsSection::Guard
        | SettingsSection::Review
        | SettingsSection::Notices
        | SettingsSection::OwnerSession => return Ok(None),
    };
    result.map_err(|why| Refusal::Invalid(BTreeMap::from([(section.name().to_owned(), why)])))
}

impl SettingsSection {
    /// The section's name, which a refused connection's reason is filed under.
    fn name(self) -> &'static str {
        match self {
            SettingsSection::General => "general",
            SettingsSection::Agents => "agents",
            SettingsSection::Roles => "roles",
            SettingsSection::Tracker => "tracker",
            SettingsSection::Slack => "slack",
            SettingsSection::Limits => "limits",
            SettingsSection::App => "app",
            SettingsSection::Guard => "guard",
            SettingsSection::Review => "review",
            SettingsSection::Notices => "notices",
            SettingsSection::OwnerSession => "owner-session",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::setup::{GitHubAccount, GitHubConnection, SetupChecks, SlackSetup, TrackerSetup};

    use crate::test_support::{RefusedChecks, configured};

    struct ConnectedChecks;

    impl SetupChecks for ConnectedChecks {
        fn tracker(
            &self,
            _repo: &Path,
            _tracker: &TrackerSetup,
            _github: Option<&str>,
        ) -> Result<String, String> {
            Ok("connected".into())
        }

        fn slack(&self, _slack: &SlackSetup) -> Result<String, String> {
            Ok("connected".into())
        }

        fn github(
            &self,
            _repo: &Path,
            _token: Option<&str>,
            _base_branch: &str,
        ) -> Result<GitHubConnection, String> {
            Ok(GitHubConnection {
                account: GitHubAccount {
                    login: "owner".into(),
                    from_gh: false,
                },
                remote: "https://github.com/acme/storefront.git".into(),
            })
        }
    }

    #[test]
    fn tracker_settings_save_sets_and_clears_the_filter() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(ConnectedChecks));
        let repo = context.repo.clone();
        let save_filter = |filter: &str| {
            save(
                &context,
                SettingsSection::Tracker,
                serde_json::json!({"kind": "github", "team": null, "filter": filter, "depth": 1,
                                   "apiKey": null}),
            )
            .unwrap_or_else(|_| panic!("the tracker settings save should succeed"))
        };
        let config_text = || std::fs::read_to_string(repo.join(".ovenspring/config.toml")).unwrap();

        // A filter-only edit needs no write access to the connection marker.
        let marker_tmp = context
            .store
            .root()
            .join(PENDING_CONNECTIONS)
            .with_extension("tmp");
        std::fs::create_dir(&marker_tmp).unwrap();
        assert!(
            PendingConnections::all().write(&context.store).is_err(),
            "the fixture must prevent a real connection marker write"
        );
        let saved = save_filter(" scripts/issue-filter ");
        assert_eq!(
            saved.config.tracker.filter.as_deref(),
            Some("scripts/issue-filter")
        );
        assert_eq!(
            Config::read(&repo).unwrap().tracker.filter.as_deref(),
            Some("scripts/issue-filter")
        );

        std::fs::remove_dir(marker_tmp).unwrap();
        PendingConnections::all().write(&context.store).unwrap();
        let cleared = save_filter("  ");
        assert_eq!(cleared.config.tracker.filter, None);
        assert_eq!(Config::read(&repo).unwrap().tracker.filter, None);
        assert!(!config_text().contains("filter"), "{}", config_text());
        let pending = pending_connections(&context.store).unwrap();
        assert!(!pending.tracker());
        assert!(pending.slack());
    }

    #[test]
    fn tracker_settings_save_writes_the_depth_and_refuses_zero() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(ConnectedChecks));
        let save_depth = |depth: u32| {
            save(
                &context,
                SettingsSection::Tracker,
                serde_json::json!({"kind": "github", "team": null, "filter": null,
                                   "depth": depth, "apiKey": null}),
            )
        };
        let stored = || Config::read(&context.repo).unwrap().tracker.depth;

        assert!(save_depth(2).is_ok());
        assert_eq!(stored(), 2);

        let Err(Refusal::Invalid(errors)) = save_depth(0) else {
            panic!("a depth of 0 should be refused");
        };
        assert_eq!(
            errors,
            BTreeMap::from([("tracker.depth".to_owned(), "Enter 1 or more.".to_owned())])
        );
        assert_eq!(stored(), 2, "a refused save stores nothing");
    }

    #[test]
    fn limits_settings_save_sets_refuses_and_clears_escalation_and_keeps_the_other_limits() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RefusedChecks));
        let save_escalation = |escalation: Option<u32>| {
            save(
                &context,
                SettingsSection::Limits,
                serde_json::json!({"issues_at_once": 2, "review_rounds": 4, "fix_ci_rounds": 5,
                                   "escalation": escalation}),
            )
        };
        let stored = || Config::read(&context.repo).unwrap().limits;
        let limits = |escalation| Limits {
            issues_at_once: 2,
            review_rounds: Some(4),
            fix_ci_rounds: Some(5),
            escalation,
        };

        assert!(save_escalation(Some(3)).is_ok());
        assert_eq!(stored(), limits(Some(3)));

        let Err(Refusal::Invalid(errors)) = save_escalation(Some(0)) else {
            panic!("an escalation of 0 should be refused");
        };
        assert_eq!(
            errors,
            BTreeMap::from([(
                "limits.escalation".to_owned(),
                "Enter 1 or more, or leave it empty to turn it off.".to_owned()
            )])
        );
        assert_eq!(stored(), limits(Some(3)), "a refused save stores nothing");

        assert!(save_escalation(None).is_ok());
        assert_eq!(stored(), limits(None));
    }

    #[test]
    fn notices_settings_save_without_checking_any_connection() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RefusedChecks));
        let before = Config::read(&context.repo).unwrap();

        let saved = save(
            &context,
            SettingsSection::Notices,
            serde_json::json!({"errors": false}),
        )
        .unwrap_or_else(|_| panic!("the notices save should not depend on a connection"));

        assert!(!saved.config.notices.errors);
        let stored = Config::read(&context.repo).unwrap();
        assert!(!stored.notices.errors);
        assert_eq!(
            Config {
                notices: before.notices.clone(),
                ..stored
            },
            before,
            "only [notices] changes"
        );
    }

    #[test]
    fn owner_session_settings_save_only_the_owner_session_section() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RefusedChecks));
        let before = Config::read(&context.repo).unwrap();
        assert!(!before.owner_session.mcp, "off until the owner turns it on");

        let saved = save(
            &context,
            SettingsSection::OwnerSession,
            serde_json::json!({"mcp": true}),
        )
        .unwrap_or_else(|_| panic!("the owner-session save should not depend on a connection"));

        assert!(saved.config.owner_session.mcp);
        let stored = Config::read(&context.repo).unwrap();
        assert!(stored.owner_session.mcp);
        assert_eq!(
            Config {
                owner_session: before.owner_session.clone(),
                ..stored
            },
            before,
            "only [owner_session] changes"
        );
    }

    #[test]
    fn failed_slack_save_restores_the_previous_verified_pair() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(ConnectedChecks));
        let before_config = Config::read(&context.repo).unwrap();
        let mut old = Credentials::default();
        old.slack.bot_token = Some("xoxb-old-pair".into());
        old.slack.app_token = Some("xapp-old-pair".into());
        credentials::write(&context.credentials, &old).unwrap();
        std::fs::create_dir(context.repo.join(".ovenspring/config.toml.saving")).unwrap();
        let request = || {
            serde_json::json!({
                "channel": "C9999999999",
                "owners": ["U9999999999"],
                "botToken": "xoxb-retry-pair",
                "appToken": "xapp-retry-pair"
            })
        };
        let failed = save(&context, SettingsSection::Slack, request());
        assert!(matches!(failed, Err(Refusal::Failed(_))));
        assert_eq!(Config::read(&context.repo).unwrap(), before_config);
        let restored = credentials::read(&context.credentials).unwrap();
        assert!(matches!(
            restored.slack.bot_token.as_deref(),
            Some("xoxb-old-pair")
        ));
        assert!(matches!(
            restored.slack.app_token.as_deref(),
            Some("xapp-old-pair")
        ));
        let pending = pending_connections(&context.store).unwrap();
        assert!(!pending.slack());
    }

    #[test]
    fn failed_retries_keep_only_the_previously_interrupted_pair_pending() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(ConnectedChecks));
        std::fs::create_dir(context.repo.join(".ovenspring/config.toml.saving")).unwrap();
        let mut interrupted = Credentials::default();
        interrupted.slack.bot_token = Some("xoxb-interrupted-pair".into());
        interrupted.slack.app_token = Some("xapp-interrupted-pair".into());
        credentials::write(&context.credentials, &interrupted).unwrap();
        context
            .store
            .write_record(
                PENDING_CONNECTIONS,
                &PendingConnections {
                    slack: true,
                    tracker: false,
                },
            )
            .unwrap();

        let failed_retry = save(
            &context,
            SettingsSection::Slack,
            serde_json::json!({
                "channel": "C9999999999", "owners": ["U9999999999"],
                "botToken": "xoxb-retry", "appToken": "xapp-retry"
            }),
        );

        assert!(matches!(failed_retry, Err(Refusal::Failed(_))));
        let restored = credentials::read(&context.credentials).unwrap();
        assert!(matches!(
            restored.slack.bot_token.as_deref(),
            Some("xoxb-interrupted-pair")
        ));
        assert!(matches!(
            restored.slack.app_token.as_deref(),
            Some("xapp-interrupted-pair")
        ));
        let pending = pending_connections(&context.store).unwrap();
        assert!(pending.slack());
        assert!(!pending.tracker());

        let failed_tracker = save(
            &context,
            SettingsSection::Tracker,
            serde_json::json!({
                "kind": "linear",
                "team": "TEAM-NEW",
                "filter": null,
                "depth": 1,
                "apiKey": "lin_api-new-value"
            }),
        );
        assert!(matches!(failed_tracker, Err(Refusal::Failed(_))));
        let restored = credentials::read(&context.credentials).unwrap();
        assert!(restored.linear.api_key.is_none());
        let pending = pending_connections(&context.store).unwrap();
        assert!(pending.slack());
        assert!(!pending.tracker());
    }
}
