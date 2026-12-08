//! Linear as the tracker, over its GraphQL API: the configured team's issues in unstarted or
//! started states, with their assignee, the issues that block them, and their place in an issue
//! tree.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::{Tracker, TrackerComment, TrackerImage, TrackerIssue, TrackerState, link_at};
use crate::http::{HttpError, Method, Request, Response, Transport, check};

pub const API: &str = "https://api.linear.app/graphql";

/// Where Linear stores uploaded files, served to the GraphQL API's own authorization.
const UPLOADS: &str = "https://uploads.linear.app/";

// 25 issues per page keeps the whole query, nested connections at Linear's default 50, under
// Linear's published single-query complexity limit of 10,000 points.
const OPEN_ISSUES: &str = r#"query OpenIssues($team: String!, $after: String) {
  issues(first: 25, after: $after, filter: {team: {key: {eq: $team}}, state: {type: {in: ["unstarted", "started"]}}}) {
    nodes {
      identifier title description url
      creator { name }
      state { name }
      assignee { id }
      labels { nodes { name } }
      comments { nodes { body user { name } } }
      inverseRelations { nodes { type issue { identifier state { type } } } }
      parent { identifier }
      subIssueSortOrder
      children(first: 1, includeArchived: true) { nodes { identifier } }
    }
    pageInfo { hasNextPage endCursor }
  }
}"#;

const ISSUE_ID: &str = r"query IssueId($key: String!) { issue(id: $key) { id } }";

const STATES: &str = r"query States($team: String!, $type: String!) {
  workflowStates(filter: {team: {key: {eq: $team}}, type: {eq: $type}}) { nodes { id position } }
}";

const UPDATE_STATE: &str = r"mutation UpdateState($id: String!, $state: String!) {
  issueUpdate(id: $id, input: {stateId: $state}) { success }
}";

const VIEWER: &str = r"query Viewer { viewer { id } }";

const TEAM: &str = r"query Team($team: String!) {
  teams(filter: {key: {eq: $team}}) { nodes { name } }
}";

const COMMENT: &str = r"mutation Comment($id: String!, $body: String!) {
  commentCreate(input: {issueId: $id, body: $body}) { success }
}";

pub struct Linear<T> {
    transport: T,
    api: String,
    token: String,
    team: String,
}

#[derive(Deserialize)]
struct Nodes<N> {
    nodes: Vec<N>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Identified {
    identifier: String,
}

#[derive(Deserialize)]
struct StateType {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Related {
    identifier: String,
    state: StateType,
}

#[derive(Deserialize)]
struct Relation {
    #[serde(rename = "type")]
    kind: String,
    issue: Related,
}

#[derive(Deserialize)]
struct RawComment {
    body: String,
    user: Option<Named>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawIssue {
    identifier: String,
    title: String,
    creator: Option<Named>,
    #[serde(default)]
    description: Option<String>,
    url: String,
    state: Named,
    assignee: Option<Id>,
    labels: Nodes<Named>,
    comments: Nodes<RawComment>,
    inverse_relations: Nodes<Relation>,
    /// Null for a top-level issue and for a parent the key cannot access.
    #[serde(default)]
    parent: Option<Identified>,
    /// Null only for a top-level issue, so with a null `parent` it tells the two apart.
    #[serde(default)]
    sub_issue_sort_order: Option<f64>,
    children: Nodes<Identified>,
}

impl RawIssue {
    /// The parent's key; empty, which no read key equals, for a parent the key cannot access.
    fn parent(&self) -> Option<String> {
        match (&self.parent, self.sub_issue_sort_order) {
            (Some(parent), _) => Some(parent.identifier.clone()),
            (None, Some(_)) => Some(String::new()),
            (None, None) => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssuePage {
    nodes: Vec<RawIssue>,
    page_info: PageInfo,
}

#[derive(Deserialize)]
struct State {
    id: String,
    position: f64,
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

#[derive(Deserialize)]
struct Mutation {
    success: bool,
}

impl<T: Transport> Linear<T> {
    pub fn new(transport: T, token: String, team: String) -> Linear<T> {
        Linear::with_api(transport, API, token, team)
    }

    pub fn with_api(transport: T, api: &str, token: String, team: String) -> Linear<T> {
        Linear {
            transport,
            api: api.to_owned(),
            token,
            team,
        }
    }

    /// The header that authorizes a request to the GraphQL API and to Linear's file storage.
    fn authorization(&self) -> (String, String) {
        // Personal API keys go as they are; OAuth tokens as bearer tokens.
        let value = if self.token.starts_with("lin_api_") {
            self.token.clone()
        } else {
            format!("Bearer {}", self.token)
        };
        ("authorization".into(), value)
    }

    /// Runs one GraphQL operation and returns `data.<field>`.
    fn query<D: DeserializeOwned>(
        &self,
        query: &str,
        variables: &Value,
        field: &str,
    ) -> Result<D, HttpError> {
        let request = Request {
            method: Method::Post,
            url: self.api.clone(),
            headers: vec![self.authorization()],
            body: Some(json!({"query": query, "variables": variables})),
            raw: None,
        };
        let response = check(&request, self.transport.send(&request)?)?;
        let value: Value = serde_json::from_slice(&response.body)
            .map_err(|e| HttpError::Decode(format!("unexpected Linear response: {e}")))?;
        if let Some(errors) = value.get("errors").and_then(Value::as_array) {
            let limited = errors.iter().any(|e| {
                e.pointer("/extensions/code").and_then(Value::as_str) == Some("RATELIMITED")
            });
            let message = errors
                .iter()
                .filter_map(|e| e.get("message").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(if limited {
                HttpError::transient(
                    crate::http::Unanswered::RateLimited,
                    format!("Linear rate limit: {message}"),
                )
            } else {
                HttpError::Decode(format!("Linear: {message}"))
            });
        }
        let data = value
            .pointer(&format!("/data/{field}"))
            .cloned()
            .ok_or_else(|| HttpError::Decode(format!("Linear returned no {field}")))?;
        serde_json::from_value(data)
            .map_err(|e| HttpError::Decode(format!("unexpected Linear {field}: {e}")))
    }

    /// The configured team's name; an error naming the key when Linear has no such team (its
    /// issue filter answers an unknown key with no issues, not an error).
    pub fn team_name(&self) -> Result<String, HttpError> {
        let teams: Nodes<Named> = self.query(TEAM, &json!({"team": self.team}), "teams")?;
        teams
            .nodes
            .into_iter()
            .next()
            .map(|t| t.name)
            .ok_or_else(|| {
                HttpError::Decode(format!("Linear has no team with the key {}", self.team))
            })
    }

    /// The id of the user the key belongs to: the account the factory acts as.
    fn viewer(&self) -> Result<String, HttpError> {
        let viewer: Id = self.query(VIEWER, &json!({}), "viewer")?;
        Ok(viewer.id)
    }

    fn issue_id(&self, key: &str) -> Result<String, HttpError> {
        let id: Id = self.query(ISSUE_ID, &json!({"key": key}), "issue")?;
        Ok(id.id)
    }

    /// The team's first workflow state of `kind` (`started`, `completed`, `canceled`).
    fn first_state(&self, kind: &str) -> Result<String, HttpError> {
        let states: Nodes<State> = self.query(
            STATES,
            &json!({"team": self.team, "type": kind}),
            "workflowStates",
        )?;
        states
            .nodes
            .into_iter()
            .min_by(|a, b| a.position.total_cmp(&b.position))
            .map(|s| s.id)
            .ok_or_else(|| HttpError::Decode(format!("the team has no {kind} state")))
    }

    /// Moves the issue to the team's first workflow state of `kind`.
    fn move_to_first(&self, key: &str, kind: &str) -> Result<(), HttpError> {
        let state = self.first_state(kind)?;
        let id = self.issue_id(key)?;
        self.mutate(
            UPDATE_STATE,
            &json!({"id": id, "state": state}),
            "issueUpdate",
        )
    }

    /// Runs a mutation, failing when Linear reports it did not succeed.
    fn mutate(&self, mutation: &str, variables: &Value, field: &str) -> Result<(), HttpError> {
        let result: Mutation = self.query(mutation, variables, field)?;
        if result.success {
            Ok(())
        } else {
            Err(HttpError::Decode(format!("Linear {field} did not succeed")))
        }
    }
}

impl<T: Transport> Tracker for Linear<T> {
    fn open_issues(&self) -> Result<Vec<TrackerIssue>, HttpError> {
        // The key's user is asked for only when some issue has an assignee.
        let mut me: Option<String> = None;
        let mut out = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let page: IssuePage = self.query(
                OPEN_ISSUES,
                &json!({"team": self.team, "after": after}),
                "issues",
            )?;
            for i in page.nodes {
                let parent = i.parent();
                let has_sub_issues = !i.children.nodes.is_empty();
                let description = i.description.unwrap_or_default();
                let mut images: Vec<TrackerImage> = Vec::new();
                for link in uploads(&description)
                    .chain(i.comments.nodes.iter().flat_map(|c| uploads(&c.body)))
                {
                    if !images.iter().any(|known| known.link == link) {
                        images.push(TrackerImage {
                            link: link.to_owned(),
                            signed: None,
                        });
                    }
                }
                let held = match i.assignee {
                    None => false,
                    Some(assignee) => {
                        let me = match &me {
                            Some(id) => id,
                            None => &*me.insert(self.viewer()?),
                        };
                        assignee.id != *me
                    }
                };
                out.push(TrackerIssue {
                    key: i.identifier,
                    title: i.title,
                    author: i.creator.map(|u| u.name).unwrap_or_default(),
                    body: description,
                    url: i.url,
                    held,
                    state: i.state.name,
                    labels: i.labels.nodes.into_iter().map(|l| l.name).collect(),
                    comments: i
                        .comments
                        .nodes
                        .into_iter()
                        .map(|c| TrackerComment {
                            author: c.user.map(|u| u.name).unwrap_or_default(),
                            body: c.body,
                        })
                        .collect(),
                    // `A blocks B` is on A; B sees it as an inverse relation. Finished blockers no
                    // longer block.
                    depends_on: i
                        .inverse_relations
                        .nodes
                        .into_iter()
                        .filter(|r| {
                            r.kind == "blocks"
                                && !matches!(r.issue.state.kind.as_str(), "completed" | "canceled")
                        })
                        .map(|r| r.issue.identifier)
                        .collect(),
                    parent,
                    has_sub_issues,
                    images,
                });
            }
            match page.page_info {
                PageInfo {
                    has_next_page: true,
                    end_cursor: Some(cursor),
                } => after = Some(cursor),
                PageInfo { .. } => return Ok(out),
            }
        }
    }

    fn comment(&self, key: &str, body: &str) -> Result<(), HttpError> {
        let id = self.issue_id(key)?;
        self.mutate(COMMENT, &json!({"id": id, "body": body}), "commentCreate")
    }

    fn start(&self, key: &str) -> Result<(), HttpError> {
        // Only the state changes. Linear has one assignee and no conditional update, so any
        // assignee write could replace a person who assigned themselves since a lookup.
        self.move_to_first(key, "started")
    }

    fn set_state(&self, key: &str, state: TrackerState) -> Result<(), HttpError> {
        let kind = match state {
            TrackerState::Done => "completed",
            TrackerState::Canceled => "canceled",
        };
        self.move_to_first(key, kind)
    }

    fn image(&self, image: &TrackerImage) -> Result<Response, HttpError> {
        if !image.link.starts_with(UPLOADS) || !TrackerImage::hosted(&image.link) {
            return Err(HttpError::Decode(format!(
                "{} is not an image Linear hosts",
                image.link
            )));
        }
        let request = Request {
            method: Method::Get,
            url: image.link.clone(),
            headers: vec![self.authorization()],
            body: None,
            raw: None,
        };
        check(&request, self.transport.send(&request)?)
    }
}

/// The links to Linear's file storage in complete markdown image syntax, `![alt](url)` or
/// `![alt](<url>)`, in order; an unclosed form displays no image, so it lists none. One inside a
/// code span is listed too: it is still the issue's own upload, and listing it changes no text.
fn uploads(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("![").filter_map(move |(at, _)| {
        let rest = text.get(at + 2..)?;
        let (_alt, target) = rest.split_once(']')?;
        let target = target.strip_prefix('(')?;
        let (target, close) = match target.strip_prefix('<') {
            Some(target) => (target, ">)"),
            None => (target, ")"),
        };
        let link = link_at(target);
        let closed = target.get(link.len()..)?.starts_with(close);
        (closed && link.starts_with(UPLOADS) && TrackerImage::hosted(link)).then_some(link)
    })
}
