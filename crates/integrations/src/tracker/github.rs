//! GitHub Issues as the tracker: the repository's own open issues, keyed `GH-<number>`, with
//! their `blocked_by` dependencies and their place in an issue tree.

use serde::Deserialize;

use super::{Tracker, TrackerComment, TrackerImage, TrackerIssue, TrackerState, link_at};
use crate::github::GitHubApi;
use crate::http::{HttpError, Method, Response, Transport};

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
    /// `body` as GitHub rendered it, where its images carry signed links.
    #[serde(default)]
    body_html: Option<String>,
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
    #[serde(default)]
    body_html: String,
}

#[derive(Deserialize)]
struct RawBlocker {
    number: u64,
    state: String,
}

impl<T: Transport> GitHubApi<T> {
    fn issue_comments(&self, n: u64) -> Result<Vec<RawIssueComment>, HttpError> {
        self.get_all_full(&self.repo_url(&format!("/issues/{n}/comments")))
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
        let raw: Vec<RawIssue> = self.get_all_full(&self.repo_url("/issues?state=open"))?;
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
            let raw_comments = if i.comments > 0 {
                self.issue_comments(i.number)?
            } else {
                Vec::new()
            };
            let parent = i.parent();
            let has_sub_issues = i.sub_issues_summary.as_ref().is_some_and(|s| s.total > 0);
            let body = i.body.unwrap_or_default();
            let mut images = Vec::new();
            for found in hosted_images(&body, i.body_html.as_deref().unwrap_or_default()).chain(
                raw_comments
                    .iter()
                    .flat_map(|c| hosted_images(&c.body, &c.body_html)),
            ) {
                if !images
                    .iter()
                    .any(|known: &TrackerImage| known.link == found.link)
                {
                    images.push(found);
                }
            }
            let comments = raw_comments
                .into_iter()
                .map(|c| TrackerComment {
                    author: c.user.map(|u| u.login).unwrap_or_default(),
                    body: c.body,
                })
                .collect();
            // Without the summary (older servers), ask; with it, ask only when something blocks.
            let depends_on = match &i.issue_dependencies_summary {
                Some(s) if s.blocked_by == 0 => Vec::new(),
                _ => self.blockers(i.number)?,
            };
            out.push(TrackerIssue {
                key: format!("{PREFIX}{}", i.number),
                title: i.title,
                author: i.user.map(|u| u.login).unwrap_or_default(),
                body,
                url: i.html_url,
                state: i.state,
                held,
                labels: i.labels.into_iter().map(|l| l.name).collect(),
                comments,
                depends_on,
                parent,
                has_sub_issues,
                images,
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

    fn image(&self, image: &TrackerImage) -> Result<Response, HttpError> {
        if let Some(signed) = &image.signed {
            if !signed.starts_with(SIGNED_PREFIX) {
                return Err(HttpError::Decode(format!(
                    "the signed link for {} is not on GitHub's image storage",
                    image.link
                )));
            }
            return self.fetch_without_credential(signed);
        }
        if !TrackerImage::hosted(&image.link) {
            return Err(not_hosted(image));
        }
        if image.link.starts_with(LEGACY_PREFIX) {
            return self.fetch_without_credential(&image.link);
        }
        if image.link.starts_with(ATTACHMENT_PREFIX) {
            // Rendering the stored link signs it afresh, whether or not the issue still shows it.
            let html = self.render_markdown(&format!("![]({})", image.link))?;
            let signed = img_sources(&html)
                .find(|src| src.starts_with(SIGNED_PREFIX))
                .ok_or_else(|| {
                    HttpError::Decode(format!("GitHub rendered no signed link for {}", image.link))
                })?;
            return self.fetch_without_credential(&signed);
        }
        Err(not_hosted(image))
    }
}

/// Where GitHub serves an uploaded image to anyone holding a signed link.
const SIGNED_PREFIX: &str = "https://private-user-images.githubusercontent.com/";
/// Where images uploaded before GitHub's signed links are served, without a credential.
const LEGACY_PREFIX: &str = "https://user-images.githubusercontent.com/";
/// How an issue's raw text links an uploaded image.
const ATTACHMENT_PREFIX: &str = "https://github.com/user-attachments/assets/";

fn not_hosted(image: &TrackerImage) -> HttpError {
    HttpError::Decode(format!("{} is not an image GitHub hosts", image.link))
}

/// The images GitHub hosts in one text, from the raw text and the HTML GitHub rendered from it.
/// GitHub's renderer decides what is an image; the raw text gives each its stable link. A signed
/// image is paired with the upload link in the raw text that holds the same uuid.
fn hosted_images<'a>(raw: &'a str, html: &'a str) -> impl Iterator<Item = TrackerImage> + 'a {
    img_sources(html).filter_map(move |src| {
        if src.starts_with(SIGNED_PREFIX) {
            let path = src.split('?').next().unwrap_or_default();
            let uuid = uuid_in(path)?;
            let link = urls(raw).find(|url| {
                (url.starts_with(ATTACHMENT_PREFIX) || url.starts_with(LEGACY_PREFIX))
                    && TrackerImage::hosted(url)
                    && url.contains(uuid)
            })?;
            Some(TrackerImage {
                link: link.to_owned(),
                signed: Some(src),
            })
        } else if src.starts_with(LEGACY_PREFIX) && urls(raw).any(|url| url == src) {
            TrackerImage::hosted(&src).then_some(TrackerImage {
                link: src,
                signed: None,
            })
        } else {
            None
        }
    })
}

/// The `src` of each `<img>` in GitHub's rendered HTML, `&amp;` unescaped.
fn img_sources(html: &str) -> impl Iterator<Item = String> + '_ {
    html.match_indices("<img").filter_map(move |(at, _)| {
        let (tag, _) = html.get(at..)?.split_once('>')?;
        // ` src=` and not `data-canonical-src=`.
        let (_, value) = tag.split_once(" src=\"")?;
        let (value, _) = value.split_once('"')?;
        Some(value.replace("&amp;", "&"))
    })
}

/// Each `https://` URL in `text`, in order, ending before whitespace or any of `<>()"'`.
fn urls(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("https://")
        .filter_map(move |(at, _)| text.get(at..).map(link_at))
}

/// The first uuid (8-4-4-4-12 hex digits) in `path`.
fn uuid_in(path: &str) -> Option<&str> {
    const UUID_LEN: usize = 36;
    (0..path.len()).find_map(|at| {
        let candidate = path.get(at..at + UUID_LEN)?;
        candidate
            .char_indices()
            .all(|(i, c)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    c == '-'
                } else {
                    c.is_ascii_hexdigit()
                }
            })
            .then_some(candidate)
    })
}
