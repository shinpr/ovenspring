//! GitHub Issues as the tracker: the repository's own open issues, keyed `GH-<number>`, with
//! their `blocked_by` dependencies and their place in an issue tree.

use serde::Deserialize;

use super::{Tracker, TrackerComment, TrackerIssue, TrackerState};
use crate::github::GitHubApi;
use crate::http::{HttpError, Method, Transport};

const PREFIX: &str = "GH-";

fn number(key: &str) -> Result<u64, HttpError> {
    key.strip_prefix(PREFIX)
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| {
            HttpError::Decode(format!(
                "{key} is not a GitHub issue key ({PREFIX}<number>)"
            ))
        })
}

#[derive(Deserialize)]
struct RawLabel {
    name: String,
}

#[derive(Deserialize)]
struct RawLogin {
    login: String,
}

#[derive(Deserialize)]
struct RawAssignee {
    id: u64,
}

#[derive(Deserialize)]
struct RawSummary {
    #[serde(default)]
    blocked_by: u64,
}

#[derive(Deserialize)]
struct RawSubIssues {
    /// Closed sub-issues count too.
    #[serde(default)]
    total: u64,
}

#[derive(Deserialize)]
struct RawIssue {
    number: u64,
    /// The API URL of the issue's own repository, the base its `parent_issue_url` is compared to.
    repository_url: String,
    title: String,
    #[serde(default)]
    user: Option<RawLogin>,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    state: String,
    #[serde(default)]
    labels: Vec<RawLabel>,
    #[serde(default)]
    comments: u64,
    #[serde(default)]
    assignees: Vec<RawAssignee>,
    /// Present on pull requests, which the issues list also returns.
    #[serde(default)]
    pull_request: Option<serde_json::Value>,
    #[serde(default)]
    issue_dependencies_summary: Option<RawSummary>,
    #[serde(default)]
    parent_issue_url: Option<String>,
    #[serde(default)]
    sub_issues_summary: Option<RawSubIssues>,
}

impl RawIssue {
    /// `GH-<n>` for a parent in this issue's repository; the URL as is for a parent elsewhere, which
    /// no read key equals.
    fn parent(&self) -> Option<String> {
        let url = self.parent_issue_url.as_ref()?;
        let same_repository = url
            .strip_prefix(self.repository_url.as_str())
            .and_then(|rest| rest.strip_prefix("/issues/"))
            .and_then(|n| n.parse::<u64>().ok());
        Some(same_repository.map_or_else(|| url.clone(), |n| format!("{PREFIX}{n}")))
    }
}

#[derive(Deserialize)]
struct RawIssueComment {
    user: Option<RawLogin>,
    #[serde(default)]
    body: String,
}

#[derive(Deserialize)]
struct RawBlocker {
    number: u64,
    state: String,
}

impl<T: Transport> GitHubApi<T> {
    fn issue_comments(&self, n: u64) -> Result<Vec<TrackerComment>, HttpError> {
        let raw: Vec<RawIssueComment> =
            self.get_all(&self.repo_url(&format!("/issues/{n}/comments")))?;
        Ok(raw
            .into_iter()
            .map(|c| TrackerComment {
                author: c.user.map(|u| u.login).unwrap_or_default(),
                body: c.body,
            })
            .collect())
    }

    fn blockers(&self, n: u64) -> Result<Vec<String>, HttpError> {
        let url = self.repo_url(&format!("/issues/{n}/dependencies/blocked_by"));
        let raw: Vec<RawBlocker> = self.get_optional(url, false)?.unwrap_or_default();
        Ok(raw
            .into_iter()
            .filter(|b| b.state == "open")
            .map(|b| format!("{PREFIX}{}", b.number))
            .collect())
    }
}

impl<T: Transport> Tracker for GitHubApi<T> {
    fn open_issues(&self) -> Result<Vec<TrackerIssue>, HttpError> {
        let raw: Vec<RawIssue> = self.get_all(&self.repo_url("/issues?state=open"))?;
        // The token's account is asked for only when some issue has an assignee.
        let mut me = None;
        let mut out = Vec::new();
        for i in raw.into_iter().filter(|i| i.pull_request.is_none()) {
            let held = if i.assignees.is_empty() {
                false
            } else {
                let me = match me {
                    Some(id) => id,
                    None => *me.insert(crate::github::GitHub::viewer(self)?.id),
                };
                i.assignees.iter().any(|a| a.id != me)
            };
            let comments = if i.comments > 0 {
                self.issue_comments(i.number)?
            } else {
                Vec::new()
            };
            // Without the summary (older servers), ask; with it, ask only when something blocks.
            let depends_on = match &i.issue_dependencies_summary {
                Some(s) if s.blocked_by == 0 => Vec::new(),
                _ => self.blockers(i.number)?,
            };
            let parent = i.parent();
            let has_sub_issues = i.sub_issues_summary.as_ref().is_some_and(|s| s.total > 0);
            out.push(TrackerIssue {
                key: format!("{PREFIX}{}", i.number),
                title: i.title,
                author: i.user.map(|u| u.login).unwrap_or_default(),
                body: i.body.unwrap_or_default(),
                url: i.html_url,
                state: i.state,
                held,
                labels: i.labels.into_iter().map(|l| l.name).collect(),
                comments,
                depends_on,
                parent,
                has_sub_issues,
            });
        }
        Ok(out)
    }

    fn comment(&self, key: &str, body: &str) -> Result<(), HttpError> {
        let url = self.repo_url(&format!("/issues/{}/comments", number(key)?));
        self.call(Method::Post, url, Some(serde_json::json!({"body": body})))
            .map(drop)
    }

    fn start(&self, key: &str) -> Result<(), HttpError> {
        let me = crate::github::GitHub::viewer(self)?.login;
        let url = self.repo_url(&format!("/issues/{}/assignees", number(key)?));
        self.call(
            Method::Post,
            url,
            Some(serde_json::json!({"assignees": [me]})),
        )
        .map(drop)
    }

    fn set_state(&self, key: &str, state: TrackerState) -> Result<(), HttpError> {
        let reason = match state {
            TrackerState::Done => "completed",
            TrackerState::Canceled => "not_planned",
        };
        let url = self.repo_url(&format!("/issues/{}", number(key)?));
        self.call(
            Method::Patch,
            url,
            Some(serde_json::json!({"state": "closed", "state_reason": reason})),
        )
        .map(drop)
    }
}
