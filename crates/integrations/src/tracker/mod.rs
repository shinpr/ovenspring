//! The issue tracker (Linear or GitHub Issues) behind one trait: open issues with their
//! dependencies for the sprint plan, and the lead's comments and state changes.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::http::HttpError;
use crate::image::Image;

pub mod github;
pub mod linear;

/// An open issue as the tracker shows it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrackerIssue {
    /// `ACME-123` (Linear) or `GH-12` (GitHub Issues): also the branch's name.
    pub key: String,
    pub title: String,
    pub author: String,
    pub body: String,
    pub url: String,
    pub state: String,
    /// Someone other than the account the factory acts as is assigned to it, alone or alongside
    /// the factory: a person holds the issue, so the factory does not take it in.
    pub held: bool,
    pub labels: Vec<String>,
    pub comments: Vec<TrackerComment>,
    /// Keys of the open issues that block this one.
    pub depends_on: Vec<String>,
    /// The key of the parent the tracker reports, whether or not the factory reads it; empty when
    /// the tracker reports a parent without naming it.
    pub parent: Option<String>,
    /// The tracker reports at least one sub-issue, open or closed.
    pub has_sub_issues: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerComment {
    pub author: String,
    pub body: String,
}

impl TrackerIssue {
    /// The snapshot agents read at `sources/issues/<key>.md`: the issue as its requester wrote it.
    /// After the description and after each comment, each of its image links found in `stored`
    /// (link → local path) is referenced once, in text order; a body with none renders as is.
    pub fn render(&self, stored: &BTreeMap<String, String>) -> String {
        let mut out = format!(
            "# {}: {}\n\n- URL: {}\n- State: {}\n",
            self.key, self.title, self.url, self.state
        );
        if !self.labels.is_empty() {
            let _ = writeln!(out, "- Labels: {}", self.labels.join(", "));
        }
        if !self.depends_on.is_empty() {
            let _ = writeln!(out, "- Blocked by: {}", self.depends_on.join(", "));
        }
        let _ = write!(
            out,
            "\n## Description\n\n{}\n",
            if self.body.trim().is_empty() {
                "(empty)"
            } else {
                self.body.trim()
            }
        );
        push_images(&mut out, &self.body, stored);
        if !self.comments.is_empty() {
            out.push_str("\n## Comments\n");
            for c in &self.comments {
                let _ = write!(out, "\n### {}\n\n{}\n", c.author, c.body.trim());
                push_images(&mut out, &c.body, stored);
            }
        }
        out
    }

    /// Reads the title and URL from the snapshot this issue rendered.
    pub fn heading(key: &str, snapshot: &str) -> Option<(String, String)> {
        let prefix = format!("# {key}: ");
        let (heading, details) = snapshot.split_once("\n\n- URL: ")?;
        let title = heading.strip_prefix(&prefix)?;
        let url = details.split_once('\n').map_or(details, |(url, _)| url);
        Some((title.to_owned(), url.to_owned()))
    }
}

/// Appends a blank line and one `![image](<path>)` line per stored image link of `body`.
fn push_images(out: &mut String, body: &str, stored: &BTreeMap<String, String>) {
    let mut paths: Vec<&str> = Vec::new();
    for link in image_links(body) {
        if let Some(path) = stored.get(link)
            && !paths.contains(&path.as_str())
        {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        return;
    }
    out.push('\n');
    for path in paths {
        let _ = writeln!(out, "![image](<{path}>)");
    }
}

/// Each URL `text` shows as an image, in text order: the target of a Markdown image
/// `![…](URL)`, up to the first whitespace or `)`, and the `src="URL"` of an HTML `<img …>` tag.
/// Plain links and `[name](url)` are not images, so a video or file posted that way is never
/// taken for one.
pub fn image_links(text: &str) -> Vec<&str> {
    let markdown = text.match_indices("![").filter_map(|(at, _)| {
        let after = text.get(at + 2..)?;
        // The alt text ends at its first `]`, which must open the target.
        let target = after.get(after.find(']')? + 1..)?.strip_prefix('(')?;
        let end = target
            .find(|c: char| c.is_whitespace() || c == ')')
            .unwrap_or(target.len());
        Some((at, target.get(..end)?))
    });
    let html = text.match_indices("<img").filter_map(|(at, _)| {
        let tag = text.get(at + 4..)?;
        let tag = tag.split_once('>').map_or(tag, |(tag, _)| tag);
        let (src, _) = tag.match_indices("src=\"").find(|(i, _)| {
            tag.get(..*i)
                .is_some_and(|before| before.ends_with(char::is_whitespace))
        })?;
        let (url, _) = tag.get(src + 5..)?.split_once('"')?;
        Some((at, url))
    });
    let mut links: Vec<(usize, &str)> = markdown
        .chain(html)
        .filter(|(_, url)| !url.is_empty())
        .collect();
    links.sort_by_key(|(at, _)| *at);
    links.into_iter().map(|(_, url)| url).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_links_are_markdown_image_targets_and_img_sources_in_text_order() {
        let text = "See <img width=\"300\" alt=\"x\" src=\"https://h/a\" /> then\n\
                    ![shot](https://h/b) and ![t](https://h/c \"title\")";

        assert_eq!(
            image_links(text),
            ["https://h/a", "https://h/b", "https://h/c"]
        );
    }

    #[test]
    fn image_links_ignore_bare_and_named_links() {
        let text =
            "https://h/video.mov [notes.pdf](https://h/notes.pdf) ![]() <a src=\"https://h/x\">";

        assert_eq!(image_links(text), Vec::<&str>::new());
    }

    #[test]
    fn render_references_each_stored_image_once_after_the_body_holding_it() {
        let issue = TrackerIssue {
            key: "GH-7".into(),
            title: "Crash".into(),
            url: "https://github.com/a/b/issues/7".into(),
            state: "open".into(),
            body: "![a](https://h/a) ![other](https://e/x) ![a again](https://h/a)".into(),
            comments: vec![
                TrackerComment {
                    author: "dana".into(),
                    body: "<img src=\"https://h/b\">".into(),
                },
                TrackerComment {
                    author: "kai".into(),
                    body: "No image.".into(),
                },
            ],
            ..TrackerIssue::default()
        };
        let stored = BTreeMap::from([
            (
                "https://h/a".to_owned(),
                "/Application Support/GH-7/a.png".to_owned(),
            ),
            ("https://h/b".to_owned(), "/s/GH-7/b.jpg".to_owned()),
        ]);

        assert_eq!(
            issue.render(&stored),
            "# GH-7: Crash\n\n- URL: https://github.com/a/b/issues/7\n- State: open\n\n\
             ## Description\n\n![a](https://h/a) ![other](https://e/x) ![a again](https://h/a)\n\n\
             ![image](</Application Support/GH-7/a.png>)\n\n## Comments\n\n### dana\n\n<img src=\"https://h/b\">\n\n\
             ![image](</s/GH-7/b.jpg>)\n\n### kai\n\nNo image.\n"
        );
    }

    #[test]
    fn heading_reads_a_title_containing_a_colon_and_url_from_the_snapshot() {
        let issue = TrackerIssue {
            key: "NOR-32".into(),
            title: "Keep this title: as selected".into(),
            url: "https://linear.app/team/issue/NOR-32".into(),
            ..TrackerIssue::default()
        };

        assert_eq!(
            TrackerIssue::heading("NOR-32", &issue.render(&BTreeMap::new())),
            Some((
                "Keep this title: as selected".into(),
                "https://linear.app/team/issue/NOR-32".into()
            ))
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackerState {
    Done,
    Canceled,
}

pub trait Tracker: Send + Sync {
    /// Open issues that are not done or canceled, with their blockers.
    fn open_issues(&self) -> Result<Vec<TrackerIssue>, HttpError>;
    fn comment(&self, key: &str, body: &str) -> Result<(), HttpError>;
    /// The factory has taken the issue. On GitHub the account the factory acts as is added to the
    /// assignees. On Linear the issue moves to the team's first started state and, when a read
    /// just before the update finds no assignee, is assigned to the account the factory acts as;
    /// that can replace a person who takes the issue between the read and the update.
    fn start(&self, key: &str) -> Result<(), HttpError>;
    fn set_state(&self, key: &str, state: TrackerState) -> Result<(), HttpError>;
    /// The image an issue's text links to at `url`, downloaded with this tracker's own access;
    /// `None`, with no request sent, when `url` is not on this tracker's upload host.
    fn image(&self, _url: &str) -> Option<Result<Image, HttpError>> {
        None
    }
}
