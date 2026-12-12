//! Settings after setup: each section of
//! `.ovenspring/config.toml`, or each task the dashboard edits several of them in, is saved on its
//! own, and the running factory reads the file again
//! for its next launch. Credentials are only ever written; they are read back as whether each is
//! set. A save checks every value and every connection it changes before it writes anything.

use std::collections::{BTreeMap, BTreeSet};

use ovenspring_agents::{assets, mcp};
use ovenspring_core::config::{
    AgentsConfig, Cli, Config, ConfigError, GuardConfig, Limits, MergeBy, NoticesConfig,
    Permissions, ReviewConfig, Role, SlackConfig, SlackPlace, TrackerKind, Way,
};
use ovenspring_core::output::Approval;
use ovenspring_integrations::channel::slack::{SlackPart, SlackRefusal};
use ovenspring_store::Store;
use ovenspring_store::credentials::{self, Credentials};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::Context;
use crate::setup::{
    AppRefused, CheckedGitHub, RunRequest, SlackForm, SlackSetup, TrackerSetup, settle_app,
    slack_refusal_key, write_config,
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

/// A connection a save changes, checked the way setup checks it before anything is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Connection {
    GitHub,
    Tracker,
    Slack,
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
    Ways,
    /// Several roles' agents at once: all of them are saved, or none.
    RoleEdits,
    /// What every role shares: the permission mode, MCP servers and denied commands.
    Access,
    /// Who merges into which branch, what a person reviews or is held by path, and review bots.
    Merging,
    /// Where the working agreements and knowledge are kept.
    Storage,
    /// GitHub's token and the issue tracker, each checked on its own or both together.
    Connections,
    /// How the owner talks with the factory: the ways, Slack, and error notices.
    Communication,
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
    /// Whether the working agreements and knowledge are kept in the repository, at the two
    /// folders above; when false, only on this machine. The folders are kept either way. Left
    /// out, the place configured stays: a dashboard opened before the upgrade does not send it.
    #[serde(default)]
    #[ts(optional)]
    agreements_in_repository: Option<bool>,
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

/// `role-edits`: the roles the owner changed, each once, saved together.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoleEditsSection {
    roles: Vec<RoleSection>,
}

/// `access`: the agent settings every role shares, and the commands no agent may run.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccessSection {
    agents: AccessAgents,
    guard: AccessGuard,
}

/// What every launch gets, each field named: an omitted one would reset a saved choice.
#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AccessAgents {
    permissions: Permissions,
    mcp: Vec<String>,
}

/// The commands no agent may run, named: an omitted list would drop every saved denial.
#[derive(Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct AccessGuard {
    deny: Vec<String>,
}

/// `merging`: who merges into which branch, the kinds of change a person reviews, what is held by
/// path, and the bots agents answer. The branch is checked on GitHub when it changes.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MergingSection {
    base_branch: String,
    merge_by: MergeBy,
    /// Category → path patterns; a category left out is not held.
    held: BTreeMap<Approval, Vec<String>>,
    /// The owner's name for each kind of change a person reviews → the words that describe it.
    person_reviews: BTreeMap<String, String>,
    bots: Vec<String>,
}

/// `storage`: in the repository, at the two folders given, or only on this machine, where the
/// folders saved before are kept for a later return. Nothing already written is moved.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StorageSection {
    agreements_in_repository: bool,
    /// Given only with the repository chosen, relative to its root.
    #[serde(default)]
    #[ts(optional)]
    agreements_path: Option<String>,
    /// Given only with the repository chosen, relative to its root.
    #[serde(default)]
    #[ts(optional)]
    knowledge_path: Option<String>,
}

/// GitHub's part of `connections`.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GitHubGroup {
    /// Empty to check again with the token already held, or with the signed-in `gh`.
    github_token: Option<String>,
}

/// `connections`: GitHub, the issue tracker, or both, each sent when it is changed or checked
/// again and `null` when it is left as saved.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionsSection {
    github: Option<GitHubGroup>,
    tracker: Option<TrackerSection>,
}

/// `communication`: the ways, Slack's details when Slack is added, changed or checked again
/// (`null` keeps them, and must be `null` while Slack is not chosen), and error notices.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommunicationSection {
    ways: Vec<Way>,
    slack: Option<SlackSection>,
    notices: NoticesConfig,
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

/// `slack`: where the factory talks, who it answers, and the tokens.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlackSection {
    /// Absent from a save that predates the choice, which meant a channel.
    #[serde(default)]
    place: SlackPlace,
    /// Kept while a direct message is chosen, for a later switch back to the channel.
    channel: Option<String>,
    owners: Vec<String>,
    /// Empty to keep the token already held.
    bot_token: Option<String>,
    /// Empty to keep the token already held.
    app_token: Option<String>,
}

/// `ways`: how the owner talks with the factory. Slack's fields come only with a save that adds
/// Slack, and are then applied and checked as the `slack` section's; removing Slack keeps them.
#[derive(Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WaysSection {
    ways: Vec<Way>,
    slack: Option<SlackSection>,
}

/// The body as section `T`, or a refusal that names no submitted value: Serde's own message can
/// quote one, such as credential text pasted into the wrong field.
fn parse<T: serde::de::DeserializeOwned>(body: Value) -> Result<T, Refusal> {
    serde_json::from_value(body).map_err(|_| {
        Refusal::Invalid(BTreeMap::from([(
            "request".to_owned(),
            "The request does not have this section's fields and values.".to_owned(),
        )]))
    })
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

/// Who merges into which branch, and what waits for the owner: the rules `general` and `merging`
/// both save.
struct MergeRules {
    base_branch: String,
    merge_by: MergeBy,
    held: BTreeMap<Approval, Vec<String>>,
    person_reviews: BTreeMap<String, String>,
}

fn apply_merge_rules(config: &mut Config, rules: MergeRules) {
    rules
        .base_branch
        .trim()
        .clone_into(&mut config.repo.base_branch);
    config.merge.by = rules.merge_by;
    config.held = rules
        .held
        .into_iter()
        .map(|(category, paths)| {
            (
                category,
                ovenspring_core::config::HeldCategory {
                    paths: lines(paths),
                },
            )
        })
        .collect();
    config.person_reviews = rules
        .person_reviews
        .into_iter()
        .map(|(name, words)| (name.trim().to_owned(), words.trim().to_owned()))
        .collect();
}

/// Sets the two folders the working agreements and knowledge are kept in, in the repository.
fn apply_folders(config: &mut Config, agreements: &str, knowledge: &str) {
    for (folder, path) in [
        (agreements, &mut config.agreements.path),
        (knowledge, &mut config.knowledge.path),
    ] {
        folder.trim().trim_end_matches('/').clone_into(path);
    }
}

/// Applies the `general` section to `config`; returns the GitHub token entered, if any.
fn apply_general(config: &mut Config, general: GeneralSection) -> Option<String> {
    apply_merge_rules(
        config,
        MergeRules {
            base_branch: general.base_branch,
            merge_by: general.merge_by,
            held: general.held,
            person_reviews: general.person_reviews,
        },
    );
    apply_folders(config, &general.agreements_path, &general.knowledge_path);
    if let Some(in_repository) = general.agreements_in_repository {
        config.agreements.in_repository = in_repository;
    }
    entered(general.github_token)
}

/// A refusal of the request as a whole.
fn refused_request(why: &str) -> Refusal {
    Refusal::Invalid(BTreeMap::from([("request".to_owned(), why.to_owned())]))
}

/// Applies `storage`: the folders only with the repository chosen, so the ones saved before stay
/// for a return to it.
fn apply_storage(config: &mut Config, storage: StorageSection) -> Result<(), Refusal> {
    match (
        storage.agreements_in_repository,
        storage.agreements_path,
        storage.knowledge_path,
    ) {
        (true, Some(agreements), Some(knowledge)) => {
            apply_folders(config, &agreements, &knowledge);
        }
        (false, None, None) => {}
        (true, _, _) => {
            return Err(refused_request(
                "Give both folders to keep them in the repository.",
            ));
        }
        (false, _, _) => {
            return Err(refused_request(
                "Folders are given only to keep them in the repository.",
            ));
        }
    }
    config.agreements.in_repository = storage.agreements_in_repository;
    Ok(())
}

/// Applies `merging`; returns GitHub for another base branch, which is checked there. Rules alone
/// are saved while GitHub is out of reach.
fn apply_merging(config: &mut Config, merging: MergingSection) -> Vec<Connection> {
    let moves = merging.base_branch.trim() != config.repo.base_branch;
    apply_merge_rules(
        config,
        MergeRules {
            base_branch: merging.base_branch,
            merge_by: merging.merge_by,
            held: merging.held,
            person_reviews: merging.person_reviews,
        },
    );
    config.review.bots = lines(merging.bots);
    moves.then_some(Connection::GitHub).into_iter().collect()
}

/// Applies the groups `connections` sends; returns them in the order they are checked, GitHub
/// first, so a tracker reading GitHub Issues is checked with the token being saved.
fn apply_connections(
    config: &mut Config,
    held: &mut Credentials,
    connections: ConnectionsSection,
) -> Result<Vec<Connection>, Refusal> {
    if connections.github.is_none() && connections.tracker.is_none() {
        return Err(refused_request(
            "Change or check GitHub, the issue tracker, or both.",
        ));
    }
    let mut changed = Vec::new();
    if let Some(github) = connections.github {
        if let Some(token) = entered(github.github_token) {
            held.github.token = Some(token);
        }
        changed.push(Connection::GitHub);
    }
    if let Some(tracker) = connections.tracker {
        apply_tracker(config, held, tracker);
        changed.push(Connection::Tracker);
    }
    Ok(changed)
}

/// Applies the tracker's settings and, for Linear, a key entered; GitHub Issues keeps no team and
/// leaves Linear's key held as it is.
fn apply_tracker(config: &mut Config, held: &mut Credentials, tracker: TrackerSection) {
    let linear = tracker.kind == TrackerKind::Linear;
    config.tracker.kind = tracker.kind;
    config.tracker.team = entered(tracker.team).filter(|_| linear);
    config.tracker.filter = entered(tracker.filter);
    config.tracker.depth = tracker.depth;
    if let Some(key) = entered(tracker.api_key).filter(|_| linear) {
        held.linear.api_key = Some(key);
    }
}

fn apply_role(config: &mut Config, section: RoleSection) {
    let role = config.roles.get_mut(section.role);
    role.cli = section.cli;
    role.model = entered(section.model);
    role.effort = entered(section.effort);
    role.skills = section.skills;
    section.append.trim().clone_into(&mut role.append);
}

/// Applies every role of `role-edits`; a save that names no role, or one role twice, is refused.
fn apply_role_edits(config: &mut Config, edits: RoleEditsSection) -> Result<(), Refusal> {
    let named: BTreeSet<Role> = edits.roles.iter().map(|r| r.role).collect();
    let refused = if edits.roles.is_empty() {
        Some("Change at least one role.")
    } else if named.len() != edits.roles.len() {
        Some("Each role can be saved once.")
    } else {
        None
    };
    if let Some(why) = refused {
        return Err(Refusal::Invalid(BTreeMap::from([(
            "request".to_owned(),
            why.to_owned(),
        )])));
    }
    for role in edits.roles {
        apply_role(config, role);
    }
    Ok(())
}

/// Applies the Slack fields to `config`, creating `[slack]` when there is none, and the tokens
/// entered to `held`; an empty token field keeps the token held.
fn apply_slack(config: &mut Config, held: &mut Credentials, slack: SlackSection) {
    config.slack = Some(SlackConfig {
        place: slack.place,
        channel: entered(slack.channel),
        owners: lines(slack.owners),
    });
    if let Some(token) = entered(slack.bot_token) {
        held.slack.bot_token = Some(token);
    }
    if let Some(token) = entered(slack.app_token) {
        held.slack.app_token = Some(token);
    }
}

/// Applies the `ways` section to `config`; returns whether it adds Slack, whose fields it then
/// applies too. Slack chosen in a file with no `[slack]` is added the same way, so its details are
/// entered here.
fn apply_ways(
    config: &mut Config,
    held: &mut Credentials,
    section: WaysSection,
) -> Result<bool, Refusal> {
    let ways: BTreeSet<Way> = section.ways.into_iter().collect();
    let adds_slack = ways.contains(&Way::Slack) && config.chosen_slack().is_none();
    let misplaced = match (adds_slack, section.slack) {
        (true, Some(slack)) => {
            apply_slack(config, held, slack);
            None
        }
        (false, None) => None,
        (true, None) => Some("Enter the Slack details."),
        (false, Some(_)) if ways.contains(&Way::Slack) => {
            Some("Slack is already chosen; change its details under Slack.")
        }
        (false, Some(_)) => Some("Slack is not chosen."),
    };
    if let Some(why) = misplaced {
        return Err(Refusal::Invalid(BTreeMap::from([(
            "slack".to_owned(),
            why.to_owned(),
        )])));
    }
    config.owner.ways = ways;
    Ok(adds_slack)
}

/// Applies `communication`'s ways and Slack; returns whether Slack's details came with it, which
/// are then checked. Adding Slack needs them, even back to a connection saved before; leaving Slack
/// as it is needs none, and leaving it out of the ways takes none.
fn apply_communication(
    config: &mut Config,
    held: &mut Credentials,
    ways: Vec<Way>,
    slack: Option<SlackSection>,
) -> Result<bool, Refusal> {
    let ways: BTreeSet<Way> = ways.into_iter().collect();
    let chosen = ways.contains(&Way::Slack);
    let adds_slack = chosen && config.chosen_slack().is_none();
    let checked = match (chosen, slack) {
        (true, Some(slack)) => {
            apply_slack(config, held, slack);
            true
        }
        (true, None) if adds_slack => {
            return Err(Refusal::Invalid(BTreeMap::from([(
                "slack".to_owned(),
                "Enter the Slack details; Slack is checked before it is added.".to_owned(),
            )])));
        }
        (false, Some(_)) => {
            return Err(Refusal::Invalid(BTreeMap::from([(
                "slack".to_owned(),
                "Slack is not chosen.".to_owned(),
            )])));
        }
        (_, None) => false,
    };
    config.owner.ways = ways;
    Ok(checked)
}

/// The configuration and credentials a save would write, changed in memory and checked first.
#[derive(Clone)]
struct Candidate {
    config: Config,
    held: Credentials,
}

/// Applies `section` from `body` to the candidate; returns the connections it changes, in the order
/// they are checked, before anything is written.
fn apply(
    context: &Context,
    candidate: &mut Candidate,
    section: SettingsSection,
    body: Value,
) -> Result<Vec<Connection>, Refusal> {
    let Candidate { config, held } = candidate;
    Ok(match section {
        SettingsSection::General => {
            let general: GeneralSection = parse(body)?;
            if let Some(token) = apply_general(config, general) {
                held.github.token = Some(token);
            }
            vec![Connection::GitHub]
        }
        SettingsSection::Agents => {
            config.agents = parse::<AgentsConfig>(body)?;
            vec![]
        }
        SettingsSection::Roles => {
            apply_role(config, parse(body)?);
            vec![]
        }
        SettingsSection::RoleEdits => {
            apply_role_edits(config, parse(body)?)?;
            vec![]
        }
        SettingsSection::Access => {
            let access: AccessSection = parse(body)?;
            config.agents = AgentsConfig {
                permissions: access.agents.permissions,
                mcp: access.agents.mcp,
            };
            config.guard.deny = lines(access.guard.deny);
            vec![]
        }
        SettingsSection::Tracker => {
            apply_tracker(config, held, parse(body)?);
            vec![Connection::Tracker]
        }
        SettingsSection::Slack => {
            apply_slack(config, held, parse(body)?);
            vec![Connection::Slack]
        }
        SettingsSection::Limits => {
            config.limits = parse::<Limits>(body)?;
            vec![]
        }
        SettingsSection::App => {
            // Commands as they are now ran before; changed ones are started once first.
            let current = config.app.start.is_some().then(|| config.app.clone());
            config.app = settle_app(
                context,
                config,
                parse::<RunRequest>(body)?,
                current.as_ref(),
            )
            .map_err(|refused| match refused {
                AppRefused::Invalid(errors) => Refusal::Invalid(errors),
                AppRefused::Failed(e) => Refusal::Failed(e),
            })?;
            vec![]
        }
        SettingsSection::Guard => {
            config.guard.deny = lines(parse::<GuardConfig>(body)?.deny);
            vec![]
        }
        SettingsSection::Review => {
            config.review.bots = lines(parse::<ReviewConfig>(body)?.bots);
            vec![]
        }
        SettingsSection::Notices => {
            config.notices = parse::<NoticesConfig>(body)?;
            vec![]
        }
        SettingsSection::Ways => {
            let adds_slack = apply_ways(config, held, parse(body)?)?;
            adds_slack
                .then_some(Connection::Slack)
                .into_iter()
                .collect()
        }
        SettingsSection::Merging => apply_merging(config, parse(body)?),
        SettingsSection::Storage => {
            apply_storage(config, parse(body)?)?;
            vec![]
        }
        SettingsSection::Connections => apply_connections(config, held, parse(body)?)?,
        SettingsSection::Communication => {
            let communication: CommunicationSection = parse(body)?;
            config.notices = communication.notices;
            let checked =
                apply_communication(config, held, communication.ways, communication.slack)?;
            checked.then_some(Connection::Slack).into_iter().collect()
        }
    })
}

/// Saves `section` from `body`. Every value is applied to a candidate read once, and every
/// connection it changes is checked with that candidate, before anything is written.
pub(crate) fn save(
    context: &Context,
    section: SettingsSection,
    body: Value,
) -> Result<Settings, Refusal> {
    let config = Config::read(&context.repo).map_err(|e| Refusal::Unconfigured(e.to_string()))?;
    let held =
        credentials::read(&context.credentials).map_err(|e| Refusal::Failed(e.to_string()))?;
    let before = Candidate { config, held };
    let mut candidate = before.clone();
    let changed = apply(context, &mut candidate, section, body)?;
    if let Err(ConfigError::Invalid { key, message, .. }) = candidate.config.check(&context.repo) {
        return Err(Refusal::Invalid(BTreeMap::from([(key, message)])));
    }
    let mut passed = Passed {
        pair: None,
        github: None,
    };
    for connection in changed {
        let github = check_connection(context, connection, &candidate.config, &candidate.held)?
            .map_err(|refused| refused.filed_under(section, connection))?;
        passed.github = passed.github.or(github);
        passed.pair = passed.pair.or(match connection {
            Connection::Slack => Some(PendingConnection::Slack),
            Connection::Tracker => Some(PendingConnection::Tracker),
            Connection::GitHub => None,
        });
    }
    commit(context, &before, &candidate, &passed).map_err(Refusal::Failed)?;
    state(context)
}

/// What a save's checks passed: the Slack or tracker connection written as a pair, and the GitHub
/// connection to record.
struct Passed {
    pair: Option<PendingConnection>,
    github: Option<CheckedGitHub>,
}

/// Writes what passed its checks. A GitHub connection checked is recorded last: the one recorded
/// before is removed ahead of the credentials, so a write that fails leaves no destination the base
/// fetch could use beside a token not checked for it. A Slack or tracker connection's credentials
/// and settings are written as a pair, once.
fn commit(
    context: &Context,
    before: &Candidate,
    after: &Candidate,
    passed: &Passed,
) -> Result<(), String> {
    let config = (after.config != before.config).then_some(&after.config);
    let held = (after.held != before.held).then_some((&before.held, &after.held));
    if let Some(github) = &passed.github {
        crate::setup::forget_connection(context, github)?;
    }
    if let Some(pair) = passed.pair {
        save_pair(context, pair, config, held)?;
    } else {
        if let Some((_, next)) = held {
            credentials::write(&context.credentials, next).map_err(|e| e.to_string())?;
        }
        if let Some(config) = config {
            write_config(&context.repo, config)?;
        }
    }
    match &passed.github {
        Some(github) => crate::setup::record_connection(&context.store, &github.connection),
        None => Ok(()),
    }
}

/// Under the writer lock, keep a two-file update pending until the verified pair is on disk.
/// `config` is `None` when the save leaves the file as it is.
fn save_pair(
    context: &Context,
    pair: PendingConnection,
    config: Option<&Config>,
    changed: Option<(&Credentials, &Credentials)>,
) -> Result<(), String> {
    let previous =
        pending_connections(&context.store).unwrap_or_else(|_| PendingConnections::all());
    let verified = previous.with(pair, false);
    let write = |config: Option<&Config>| config.map_or(Ok(()), |c| write_config(&context.repo, c));
    let Some((old, next)) = changed else {
        write(config)?;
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
    if let Err(error) = write(config) {
        credentials::write(&context.credentials, old)
            .map_err(|e| format!("{error}; restoring the previous credentials failed: {e}"))?;
        previous.write(&context.store)?;
        return Err(error);
    }
    verified.write(&context.store)
}

/// Checks `connection` the way setup checks it, so a wrong token, base branch, key or channel is
/// refused instead of saved. A value the check needs and the save lacks is refused under its
/// field; the check's own reason is the inner error. Returns the GitHub connection a save passed,
/// for the save to record.
fn check_connection(
    context: &Context,
    connection: Connection,
    config: &Config,
    held: &Credentials,
) -> Result<Result<Option<CheckedGitHub>, CheckRefusal>, Refusal> {
    let missing = |field: &str, what: &str| {
        Refusal::Invalid(BTreeMap::from([(
            field.to_owned(),
            format!("Enter the {what}."),
        )]))
    };
    Ok(match connection {
        Connection::GitHub => crate::setup::check_github(
            context,
            held.github.token.as_deref(),
            &config.repo.base_branch,
        )
        .map(Some)
        .map_err(CheckRefusal::from),
        Connection::Tracker => {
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
                .map_err(CheckRefusal::from)
        }
        Connection::Slack => {
            let details = config
                .slack
                .as_ref()
                .ok_or_else(|| missing("slack.channel", "Slack channel ID"))?;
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
                place: details.place,
                channel: details.channel.clone(),
                owner: details.owners.first().cloned().unwrap_or_default(),
            };
            context
                .checks
                .slack(&slack)
                .map(|_| None)
                .map_err(|SlackRefusal { part, why }| CheckRefusal {
                    slack: Some((part, details.place)),
                    why,
                })
        }
    })
}

/// Why a connection check refused, and, when the check was Slack's, the value it refused and the
/// place it checked.
struct CheckRefusal {
    slack: Option<(SlackPart, SlackPlace)>,
    why: String,
}

impl CheckRefusal {
    /// The refusal as `section`'s save answers it: a Slack refusal under the key its form shows it
    /// at for the place checked; in `connections` under the connection's legacy section, in
    /// `merging` under the base branch it checked; any other under the section's own name.
    fn filed_under(self, section: SettingsSection, connection: Connection) -> Refusal {
        let field = match (section, self.slack) {
            (SettingsSection::Slack, Some((part, place))) => {
                slack_refusal_key(SlackForm::Slack, part, place)
            }
            (SettingsSection::Ways | SettingsSection::Communication, Some((part, place))) => {
                slack_refusal_key(SlackForm::Ways, part, place)
            }
            (SettingsSection::Connections, _) => match connection {
                Connection::GitHub => SettingsSection::General.name(),
                Connection::Tracker | Connection::Slack => SettingsSection::Tracker.name(),
            },
            (SettingsSection::Merging, _) => "repo.base_branch",
            _ => section.name(),
        };
        Refusal::Invalid(BTreeMap::from([(field.to_owned(), self.why)]))
    }
}

impl From<String> for CheckRefusal {
    fn from(why: String) -> Self {
        CheckRefusal { slack: None, why }
    }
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
            SettingsSection::Ways => "ways",
            SettingsSection::RoleEdits => "role-edits",
            SettingsSection::Access => "access",
            SettingsSection::Merging => "merging",
            SettingsSection::Storage => "storage",
            SettingsSection::Connections => "connections",
            SettingsSection::Communication => "communication",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::setup::{
        CheckedGitHub, GitHubAccount, GitHubConnection, SetupChecks, SlackSetup, TrackerSetup,
    };
    use ovenspring_daemon::token_account::TokenAccount;
    use ovenspring_integrations::github::{Account, GitRemote};

    use crate::test_support::{RefusedChecks, configured};
    use ovenspring_integrations::channel::Place;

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

        fn slack(&self, _slack: &SlackSetup) -> Result<String, SlackRefusal> {
            Ok("connected".into())
        }

        fn github(
            &self,
            _repo: &Path,
            token: Option<&str>,
            _base_branch: &str,
        ) -> Result<CheckedGitHub, String> {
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

    /// Every Slack check it is asked for, answered as passed, or refusing `refuses`.
    #[derive(Default)]
    struct RecordedSlackChecks {
        checked: std::sync::Mutex<Vec<SlackSetup>>,
        refuses: Option<SlackPart>,
    }

    impl SetupChecks for RecordedSlackChecks {
        fn tracker(&self, _: &Path, _: &TrackerSetup, _: Option<&str>) -> Result<String, String> {
            Err("the tracker is not checked here".into())
        }

        fn slack(&self, slack: &SlackSetup) -> Result<String, SlackRefusal> {
            self.checked.lock().unwrap().push(slack.clone());
            match self.refuses {
                Some(part) => Err(SlackRefusal {
                    part,
                    why: format!("Slack refused the {part:?}"),
                }),
                None => Ok("connected".into()),
            }
        }

        fn github(&self, _: &Path, _: Option<&str>, _: &str) -> Result<CheckedGitHub, String> {
            Err("GitHub is not checked here".into())
        }
    }

    fn hold_slack_tokens(context: &crate::Context, bot: &str, app: &str) -> Credentials {
        let mut held = Credentials::default();
        held.slack.bot_token = Some(bot.into());
        held.slack.app_token = Some(app.into());
        credentials::write(&context.credentials, &held).unwrap();
        held
    }

    /// Rewrites the configuration with only the session chosen and no `[slack]`.
    fn session_only(context: &crate::Context) -> Config {
        let mut config = Config::read(&context.repo).unwrap();
        config.owner.ways = BTreeSet::from([Way::Session]);
        config.slack = None;
        crate::setup::write_config(&context.repo, &config).unwrap();
        config
    }

    fn invalid(result: Result<Settings, Refusal>) -> BTreeMap<String, String> {
        match result {
            Err(Refusal::Invalid(errors)) => errors,
            Err(Refusal::Failed(e) | Refusal::Unconfigured(e)) => panic!("refused otherwise: {e}"),
            Ok(_) => panic!("saved"),
        }
    }

    #[test]
    fn removing_slack_writes_only_the_ways_and_keeps_slack_its_tokens_and_notices() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RefusedChecks));
        let held = hold_slack_tokens(&context, "xoxb-kept", "xapp-kept");
        let Ok(_) = save(
            &context,
            SettingsSection::Notices,
            serde_json::json!({"errors": false}),
        ) else {
            panic!("the notices save should succeed");
        };
        let before = Config::read(&context.repo).unwrap();

        let saved = save(
            &context,
            SettingsSection::Ways,
            serde_json::json!({"ways": ["session"], "slack": null}),
        )
        .unwrap_or_else(|_| panic!("removing Slack should check no connection"));

        let session = BTreeSet::from([Way::Session]);
        assert_eq!(saved.config.owner.ways, session);
        let stored = Config::read(&context.repo).unwrap();
        assert_eq!(
            Config {
                owner: before.owner.clone(),
                ..stored.clone()
            },
            before,
            "only [owner] changes; [slack] and [notices] are kept"
        );
        assert_eq!(stored.owner.ways, session);
        assert_eq!(credentials::read(&context.credentials).unwrap(), held);
        assert_eq!(
            pending_connections(&context.store).unwrap(),
            PendingConnections::default()
        );
    }

    #[test]
    fn adding_slack_applies_its_fields_and_checks_them_with_the_kept_or_entered_tokens() {
        let temp = tempfile::tempdir().unwrap();
        let checks = Arc::new(RecordedSlackChecks::default());
        let context = configured(temp.path(), checks.clone());
        hold_slack_tokens(&context, "xoxb-kept", "xapp-kept");
        session_only(&context);

        let saved = save(
            &context,
            SettingsSection::Ways,
            serde_json::json!({"ways": ["slack", "session"], "slack": {
                "channel": " C0222222222 ", "owners": [" U0222222222 ", ""],
                "botToken": "", "appToken": " xapp-entered "}}),
        )
        .unwrap_or_else(|_| panic!("adding Slack with a passing check should save"));

        let checked = checks.checked.lock().unwrap().clone();
        assert_eq!(checked.len(), 1, "one Slack check");
        let [slack] = &checked[..] else {
            unreachable!()
        };
        assert_eq!(
            (
                slack.bot_token.as_str(),
                slack.app_token.as_str(),
                slack.channel.as_deref().unwrap_or_default(),
                slack.owner.as_str()
            ),
            ("xoxb-kept", "xapp-entered", "C0222222222", "U0222222222")
        );
        let stored = Config::read(&context.repo).unwrap();
        assert_eq!(stored, saved.config);
        assert_eq!(
            stored.owner.ways,
            BTreeSet::from([Way::Slack, Way::Session])
        );
        assert_eq!(
            stored.chosen_slack(),
            Some(&SlackConfig {
                place: SlackPlace::Channel,
                channel: Some("C0222222222".into()),
                owners: vec!["U0222222222".into()],
            })
        );
        let held = credentials::read(&context.credentials).unwrap();
        assert_eq!(
            (
                held.slack.bot_token.as_deref(),
                held.slack.app_token.as_deref()
            ),
            (Some("xoxb-kept"), Some("xapp-entered"))
        );
    }

    #[test]
    fn slack_chosen_with_no_slack_details_takes_them_from_a_ways_save() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RecordedSlackChecks::default()));
        hold_slack_tokens(&context, "xoxb-kept", "xapp-kept");
        let mut config = Config::read(&context.repo).unwrap();
        config.owner.ways = BTreeSet::from([Way::Slack]);
        config.slack = None;
        crate::setup::write_config(&context.repo, &config).unwrap();

        let saved = save(
            &context,
            SettingsSection::Ways,
            serde_json::json!({"ways": ["slack"], "slack": {
                "channel": "C0222222222", "owners": ["U0222222222"],
                "botToken": "xoxb-entered", "appToken": "xapp-entered"}}),
        )
        .unwrap_or_else(|_| panic!("entering the missing Slack details should save"));

        assert_eq!(
            saved.config.chosen_slack(),
            Some(&SlackConfig {
                place: SlackPlace::Channel,
                channel: Some("C0222222222".into()),
                owners: vec!["U0222222222".into()],
            })
        );
        assert_eq!(saved.problem, None);
    }

    #[test]
    fn adding_slack_saves_its_tokens_as_a_pending_pair() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RecordedSlackChecks::default()));
        let old = hold_slack_tokens(&context, "xoxb-old-pair", "xapp-old-pair");
        let before = session_only(&context);
        std::fs::create_dir(context.repo.join(".ovenspring/config.toml.saving")).unwrap();

        let failed = save(
            &context,
            SettingsSection::Ways,
            serde_json::json!({"ways": ["slack"], "slack": {
                "channel": "C0222222222", "owners": ["U0222222222"],
                "botToken": "xoxb-new-pair", "appToken": "xapp-new-pair"}}),
        );

        assert!(matches!(failed, Err(Refusal::Failed(_))));
        assert_eq!(Config::read(&context.repo).unwrap(), before);
        assert_eq!(
            credentials::read(&context.credentials).unwrap(),
            old,
            "the pair Slack was connected with is restored"
        );
        assert!(!pending_connections(&context.store).unwrap().slack());
    }

    #[test]
    fn a_ways_save_refused_by_the_slack_check_or_its_rules_saves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RefusedChecks));
        let held = hold_slack_tokens(&context, "xoxb-kept", "xapp-kept");
        let slack = serde_json::json!({"channel": "C0222222222", "owners": ["U0222222222"],
                                       "botToken": null, "appToken": null});
        let refusal = |ways: serde_json::Value, slack: &serde_json::Value| {
            invalid(save(
                &context,
                SettingsSection::Ways,
                serde_json::json!({"ways": ways, "slack": slack}),
            ))
        };
        let one = |key: &str, why: &str| BTreeMap::from([(key.to_owned(), why.to_owned())]);
        let slack_chosen = Config::read(&context.repo).unwrap();

        assert_eq!(
            refusal(serde_json::json!([]), &serde_json::Value::Null),
            one(
                "owner.ways",
                "Choose Slack, your coding agent session, or both."
            )
        );
        assert_eq!(
            refusal(serde_json::json!(["slack", "session"]), &slack),
            one(
                "slack",
                "Slack is already chosen; change its details under Slack."
            )
        );
        assert_eq!(
            refusal(serde_json::json!(["session"]), &slack),
            one("slack", "Slack is not chosen.")
        );
        assert_eq!(
            invalid(save(&context, SettingsSection::Slack, slack.clone())),
            one("app_token", "Slack refused"),
            "the slack section files an app-level token refusal under its field"
        );
        assert_eq!(Config::read(&context.repo).unwrap(), slack_chosen);

        let session_chosen = session_only(&context);
        assert_eq!(
            refusal(serde_json::json!(["slack"]), &serde_json::Value::Null),
            one("slack", "Enter the Slack details.")
        );
        let replacing = serde_json::json!({"channel": "C0222222222", "owners": ["U0222222222"],
                                           "botToken": "xoxb-refused", "appToken": "xapp-refused"});
        assert_eq!(
            refusal(serde_json::json!(["slack"]), &replacing),
            one("app_token", "Slack refused"),
            "a check refusal is filed under the field of the value Slack refused"
        );
        assert_eq!(Config::read(&context.repo).unwrap(), session_chosen);
        assert_eq!(credentials::read(&context.credentials).unwrap(), held);
        assert_eq!(
            pending_connections(&context.store).unwrap(),
            PendingConnections::default()
        );
    }

    const EVERY_PART: [SlackPart; 6] = [
        SlackPart::BotToken,
        SlackPart::AppToken,
        SlackPart::Channel,
        SlackPart::Member,
        SlackPart::DirectMessage,
        SlackPart::ChannelScopes,
    ];

    /// A repository whose Slack check refuses `part`, with both tokens held.
    fn refusing(temp: &Path, part: SlackPart) -> (crate::Context, Arc<RecordedSlackChecks>) {
        let checks = Arc::new(RecordedSlackChecks {
            refuses: Some(part),
            ..RecordedSlackChecks::default()
        });
        let context = configured(temp, checks.clone());
        hold_slack_tokens(&context, "xoxb-kept", "xapp-kept");
        (context, checks)
    }

    fn section_for(place: SlackPlace) -> serde_json::Value {
        match place {
            SlackPlace::Channel => serde_json::json!({"place": "channel",
                "channel": "C0222222222", "owners": ["U0222222222"],
                "botToken": null, "appToken": null}),
            SlackPlace::DirectMessage => serde_json::json!({"place": "direct-message",
                "channel": "C0123456789", "owners": ["U0222222222"],
                "botToken": null, "appToken": null}),
        }
    }

    fn checked_place(checks: &RecordedSlackChecks) -> Vec<Place> {
        let checked = checks.checked.lock().unwrap();
        checked.iter().map(|s| s.place().unwrap()).collect()
    }

    #[test]
    fn a_slack_save_refused_by_its_check_is_answered_under_slackrow_s_key_for_the_drafted_place() {
        for (place, drafted) in [
            (SlackPlace::Channel, Place::Channel("C0222222222".into())),
            (
                SlackPlace::DirectMessage,
                Place::DirectMessage("U0222222222".into()),
            ),
        ] {
            for part in EVERY_PART {
                let temp = tempfile::tempdir().unwrap();
                let (context, checks) = refusing(temp.path(), part);
                let before = Config::read(&context.repo).unwrap();

                let errors = invalid(save(&context, SettingsSection::Slack, section_for(place)));

                let key = match (part, place) {
                    (SlackPart::ChannelScopes, _) => "bot_token",
                    (SlackPart::AppToken, _) => "app_token",
                    (SlackPart::Member | SlackPart::DirectMessage, SlackPlace::DirectMessage) => {
                        "slack.owners"
                    }
                    _ => "slack",
                };
                assert_eq!(
                    errors,
                    BTreeMap::from([(key.to_owned(), format!("Slack refused the {part:?}"))]),
                    "{part:?} with {place:?}"
                );
                assert_eq!(checked_place(&checks), std::slice::from_ref(&drafted));
                assert_eq!(Config::read(&context.repo).unwrap(), before);
            }
        }
    }

    #[test]
    fn a_slackrow_switch_from_a_direct_message_to_a_channel_answers_the_app_token_under_its_field()
    {
        let temp = tempfile::tempdir().unwrap();
        let (context, checks) = refusing(temp.path(), SlackPart::AppToken);
        let mut config = Config::read(&context.repo).unwrap();
        config.slack = Some(SlackConfig {
            place: SlackPlace::DirectMessage,
            channel: Some("C0123456789".into()),
            owners: vec!["U0123456789".into()],
        });
        crate::setup::write_config(&context.repo, &config).unwrap();

        let errors = invalid(save(
            &context,
            SettingsSection::Slack,
            serde_json::json!({"place": "channel", "channel": "C0123456789",
                "owners": ["U0123456789"], "botToken": null, "appToken": "xapp-new"}),
        ));

        assert_eq!(
            errors,
            BTreeMap::from([(
                "app_token".to_owned(),
                "Slack refused the AppToken".to_owned()
            )])
        );
        assert_eq!(
            checked_place(&checks),
            [Place::Channel("C0123456789".into())]
        );
        assert_eq!(Config::read(&context.repo).unwrap(), config);
    }

    #[test]
    fn a_ways_save_adding_slack_answers_its_check_s_refusal_under_the_refused_field_by_place() {
        for (place, drafted) in [
            (SlackPlace::Channel, Place::Channel("C0222222222".into())),
            (
                SlackPlace::DirectMessage,
                Place::DirectMessage("U0222222222".into()),
            ),
        ] {
            for part in EVERY_PART {
                let temp = tempfile::tempdir().unwrap();
                let (context, checks) = refusing(temp.path(), part);
                let before = session_only(&context);

                let errors = invalid(save(
                    &context,
                    SettingsSection::Ways,
                    serde_json::json!({"ways": ["slack"], "slack": section_for(place)}),
                ));

                let key = match part {
                    SlackPart::BotToken | SlackPart::ChannelScopes => "bot_token",
                    SlackPart::AppToken => "app_token",
                    SlackPart::Channel => "slack.channel",
                    SlackPart::Member | SlackPart::DirectMessage => "slack.owners",
                };
                assert_eq!(
                    errors,
                    BTreeMap::from([(key.to_owned(), format!("Slack refused the {part:?}"))]),
                    "{part:?} with {place:?}"
                );
                assert_eq!(checked_place(&checks), std::slice::from_ref(&drafted));
                assert_eq!(Config::read(&context.repo).unwrap(), before);
            }
        }
    }

    #[test]
    fn a_slack_save_with_a_direct_message_keeps_the_saved_channel_for_a_switch_back() {
        let temp = tempfile::tempdir().unwrap();
        let context = configured(temp.path(), Arc::new(RecordedSlackChecks::default()));
        hold_slack_tokens(&context, "xoxb-kept", "xapp-kept");

        let saved = save(
            &context,
            SettingsSection::Slack,
            section_for(SlackPlace::DirectMessage),
        )
        .unwrap_or_else(|_| panic!("a passing direct message should save"));

        assert_eq!(
            saved.config.chosen_slack(),
            Some(&SlackConfig {
                place: SlackPlace::DirectMessage,
                channel: Some("C0123456789".into()),
                owners: vec!["U0222222222".into()],
            })
        );
        assert_eq!(Config::read(&context.repo).unwrap(), saved.config);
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
