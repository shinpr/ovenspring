//! The tracker adapters against recorded Linear and GitHub responses: open issues with their
//! blockers, comments, and state changes.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        reason = "tests fail loudly"
    )
)]

mod common;

use std::collections::BTreeMap;

use common::Recorded;
use ovenspring_integrations::github::{GitHubApi, RepoId};
use ovenspring_integrations::http::{HttpError, Method, Unanswered};
use ovenspring_integrations::tracker::linear::Linear;
use ovenspring_integrations::tracker::{Tracker, TrackerComment, TrackerState};
use serde_json::json;

const LINEAR: &str = "https://linear.test/graphql";
const REPO: &str = "https://api.test/repos/acme/storefront";

fn linear(t: &Recorded) -> Linear<&Recorded> {
    Linear::with_api(t, LINEAR, "lin_api_fixture0001".into(), "ACME".into())
}

fn linear_issue(key: &str, blockers: &serde_json::Value) -> serde_json::Value {
    json!({
        "identifier": key, "title": format!("Title of {key}"), "description": "As written.",
        "url": format!("https://linear.app/acme/issue/{key}"), "priority": 2,
        "creator": {"name": format!("Creator of {key}")},
        "state": {"name": "Todo", "type": "unstarted"},
        "labels": {"nodes": [{"name": "Feature"}]},
        "comments": {"nodes": [{"body": "Also on mobile.", "user": {"name": "Dana"}}]},
        "inverseRelations": {"nodes": blockers},
        "children": {"nodes": []}
    })
}

#[test]
fn linear_reads_open_issues_across_pages_with_their_open_blockers() {
    let mut second = linear_issue(
        "ACME-2",
        &json!([
            {"type": "blocks", "issue": {"identifier": "ACME-1", "state": {"type": "unstarted"}}},
            {"type": "blocks", "issue": {"identifier": "ACME-0", "state": {"type": "completed"}}},
            {"type": "related", "issue": {"identifier": "ACME-9", "state": {"type": "started"}}}
        ]),
    );
    second["creator"] = serde_json::Value::Null;
    second["state"] = json!({"name": "In Progress", "type": "started"});
    let t = Recorded::new()
        .on_body(
            LINEAR,
            "\"after\":null",
            &json!({"data": {"issues": {
                "nodes": [linear_issue("ACME-1", &json!([]))],
                "pageInfo": {"hasNextPage": true, "endCursor": "c1"}
            }}}),
        )
        .on_body(
            LINEAR,
            "\"after\":\"c1\"",
            &json!({"data": {"issues": {
                "nodes": [second],
                "pageInfo": {"hasNextPage": false, "endCursor": "c2"}
            }}}),
        );
    let issues = linear(&t).open_issues().unwrap();
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].key, "ACME-1");
    assert_eq!(issues[0].author, "Creator of ACME-1");
    assert_eq!(issues[1].author, "");
    assert_eq!(issues[1].state, "In Progress");
    assert_eq!(issues[0].depends_on, [] as [String; 0]);
    assert_eq!(
        issues[1].depends_on,
        ["ACME-1"],
        "only an open `blocks` relation is a dependency"
    );
    assert_eq!(issues[1].labels, ["Feature"]);
    assert_eq!(
        issues[1].comments,
        [TrackerComment {
            author: "Dana".into(),
            body: "Also on mobile.".into()
        }]
    );

    let sent = t.sent();
    assert_eq!(
        sent[0].headers,
        [("authorization".to_owned(), "lin_api_fixture0001".to_owned())]
    );
    let query = sent[0].body.as_ref().unwrap()["query"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(query.contains(r#"in: ["unstarted", "started"]"#));
    assert!(query.contains("creator { name }"));
    assert_eq!(sent[0].body.as_ref().unwrap()["variables"]["team"], "ACME");

    let rendered = issues[1].render(&BTreeMap::new());
    assert!(
        rendered.contains("# ACME-2: Title of ACME-2")
            && rendered.contains("- Blocked by: ACME-1")
            && rendered.contains("As written.")
    );
}

#[test]
fn linear_marks_an_issue_held_only_when_someone_other_than_the_keys_user_is_assigned() {
    let issue = |key: &str, assignee: serde_json::Value| {
        let mut issue = linear_issue(key, &json!([]));
        issue["state"] = json!({"name": "In Progress", "type": "started"});
        issue["assignee"] = assignee;
        issue
    };
    let t = Recorded::new()
        .on_body(
            LINEAR,
            "query OpenIssues",
            &json!({"data": {"issues": {
                "nodes": [
                    issue("ACME-1", json!({"id": "user-1"})),
                    issue("ACME-2", json!({"id": "user-2"})),
                    issue("ACME-3", serde_json::Value::Null)
                ],
                "pageInfo": {"hasNextPage": false, "endCursor": null}
            }}}),
        )
        .on_body(
            LINEAR,
            "query Viewer",
            &json!({"data": {"viewer": {"id": "user-1"}}}),
        );
    let issues = linear(&t).open_issues().unwrap();
    let held: Vec<(&str, bool)> = issues.iter().map(|i| (i.key.as_str(), i.held)).collect();
    assert_eq!(
        held,
        [("ACME-1", false), ("ACME-2", true), ("ACME-3", false)],
        "a started issue assigned to the key's user or to no one is free; to anyone else, held"
    );
    let viewer_asks = t
        .sent()
        .iter()
        .filter(|r| r.body.as_ref().unwrap()["query"] == "query Viewer { viewer { id } }")
        .count();
    assert_eq!(viewer_asks, 1, "the key's user is asked for once per read");
    let read = t
        .sent()
        .into_iter()
        .map(|r| r.body.unwrap())
        .find(|b| b["query"].as_str().unwrap().contains("query OpenIssues"))
        .unwrap();
    assert!(
        read["query"].as_str().unwrap().contains("assignee { id }"),
        "the read asks Linear for each issue's assignee"
    );
}

#[test]
fn linear_moves_an_issue_to_the_teams_first_state_of_the_kind_and_comments() {
    let t = Recorded::new()
        .on_body(
            LINEAR,
            "query States",
            &json!({"data": {"workflowStates": {"nodes": [
                {"id": "st-done-late", "position": 3.0}, {"id": "st-done", "position": 1.0}
            ]}}}),
        )
        .on_body(
            LINEAR,
            "query IssueId",
            &json!({"data": {"issue": {"id": "uuid-1"}}}),
        )
        .on_body(
            LINEAR,
            "mutation UpdateState",
            &json!({"data": {"issueUpdate": {"success": true}}}),
        )
        .on_body(
            LINEAR,
            "mutation Comment",
            &json!({"data": {"commentCreate": {"success": true}}}),
        );
    let l = linear(&t);
    l.set_state("ACME-1", TrackerState::Done).unwrap();
    l.comment("ACME-1", "Already done: see tests/export.test.ts.")
        .unwrap();
    let bodies: Vec<serde_json::Value> = t.sent().into_iter().map(|r| r.body.unwrap()).collect();
    let variables = |operation: &str| {
        bodies
            .iter()
            .find(|b| b["query"].as_str().unwrap().contains(operation))
            .unwrap()["variables"]
            .clone()
    };
    assert_eq!(
        variables("query States"),
        json!({"team": "ACME", "type": "completed"})
    );
    assert_eq!(
        variables("mutation UpdateState"),
        json!({"id": "uuid-1", "state": "st-done"})
    );
    assert_eq!(
        variables("mutation Comment"),
        json!({"id": "uuid-1", "body": "Already done: see tests/export.test.ts."})
    );
}

#[test]
fn linear_errors_are_reported_and_its_rate_limit_is_transient() {
    let t = Recorded::new().on_body(LINEAR, "OpenIssues", &json!({"errors": [{"message": "Rate limit exceeded", "extensions": {"code": "RATELIMITED"}}]}));
    assert!(matches!(
        linear(&t).open_issues(),
        Err(HttpError::Transient {
            why: Unanswered::RateLimited,
            ..
        })
    ));
    let t = Recorded::new().on_body(
        LINEAR,
        "OpenIssues",
        &json!({"errors": [{"message": "Team not found"}]}),
    );
    let err = linear(&t).open_issues().unwrap_err().to_string();
    assert!(err.contains("Team not found"), "{err}");
}

#[test]
fn linear_names_a_team_key_it_does_not_know() {
    let t = Recorded::new().on_body(
        LINEAR,
        "query Team",
        &json!({"data": {"teams": {"nodes": []}}}),
    );
    let err = linear(&t).team_name().unwrap_err().to_string();
    assert!(err.contains("no team with the key"), "{err}");
    let t = Recorded::new().on_body(
        LINEAR,
        "query Team",
        &json!({"data": {"teams": {"nodes": [{"name": "Storefront"}]}}}),
    );
    assert_eq!(linear(&t).team_name().unwrap(), "Storefront");
}

#[test]
fn linear_mutation_that_does_not_succeed_is_an_error() {
    let t = Recorded::new()
        .on_body(
            LINEAR,
            "query IssueId",
            &json!({"data": {"issue": {"id": "uuid-1"}}}),
        )
        .on_body(
            LINEAR,
            "mutation Comment",
            &json!({"data": {"commentCreate": {"success": false}}}),
        );
    let err = linear(&t)
        .comment("ACME-1", "Already done.")
        .unwrap_err()
        .to_string();
    assert!(err.contains("commentCreate did not succeed"), "{err}");
}

fn github(t: &Recorded) -> GitHubApi<&Recorded> {
    GitHubApi::with_base(
        t,
        "https://api.test",
        RepoId {
            owner: "acme".into(),
            name: "storefront".into(),
            remote: "https://github.com/acme/storefront.git".into(),
        },
        "tok".into(),
    )
}

#[test]
fn github_issues_reads_open_issues_without_pull_requests_and_with_open_blockers() {
    let t = Recorded::new()
        .on((Method::Get, &format!("{REPO}/issues?state=open&per_page=100")), 200, &json!([
            {"repository_url": REPO, "number": 12, "title": "Export", "body": "CSV please", "html_url": "https://github.com/acme/storefront/issues/12",
             "user": {"login": "octocat"}, "state": "open", "labels": [{"name": "feature"}], "comments": 1,
             "assignees": [{"login": "shin", "id": 7}],
             "issue_dependencies_summary": {"blocked_by": 1, "blocking": 0}},
            {"repository_url": REPO, "number": 13, "title": "Import", "body": null, "html_url": "https://github.com/acme/storefront/issues/13",
             "state": "open", "labels": [], "comments": 0, "issue_dependencies_summary": {"blocked_by": 0, "blocking": 1}},
            {"repository_url": REPO, "number": 15, "title": "Search", "body": "", "html_url": "https://github.com/acme/storefront/issues/15",
             "state": "open", "labels": [], "comments": 0, "assignees": [{"login": "shin", "id": 7}, {"login": "dana", "id": 8}],
             "issue_dependencies_summary": {"blocked_by": 0, "blocking": 0}},
            {"repository_url": REPO, "number": 16, "title": "Billing", "body": "", "html_url": "https://github.com/acme/storefront/issues/16",
             "state": "open", "labels": [], "comments": 0, "assignees": [{"login": "dana", "id": 8}],
             "issue_dependencies_summary": {"blocked_by": 0, "blocking": 0}},
            {"repository_url": REPO, "number": 14, "title": "A pull request", "html_url": "https://github.com/acme/storefront/pull/14",
             "state": "open", "pull_request": {"url": "x"}}
        ]))
        .on((Method::Get, &format!("{REPO}/issues/12/comments?per_page=100")), 200, &json!([
            {"id": 1, "user": {"login": "dana"}, "body": "Also on mobile."}
        ]))
        .on((Method::Get, &format!("{REPO}/issues/12/dependencies/blocked_by")), 200, &json!([
            {"number": 13, "state": "open"}, {"number": 9, "state": "closed"}
        ]))
        .on((Method::Get, "https://api.test/user"), 200, &json!({"login": "shin", "id": 7}));
    let issues = github(&t).open_issues().unwrap();
    let keys: Vec<&str> = issues.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["GH-12", "GH-13", "GH-15", "GH-16"]);
    let held: Vec<bool> = issues.iter().map(|i| i.held).collect();
    assert_eq!(
        held,
        [false, false, true, true],
        "assigned only to the token's account or to no one is free; to a person, alone or alongside it, held"
    );
    assert_eq!(
        t.sent().iter().filter(|r| r.url.ends_with("/user")).count(),
        1,
        "the token's account is asked for once per read"
    );
    assert_eq!(issues[0].depends_on, ["GH-13"]);
    assert_eq!(issues[0].author, "octocat");
    assert_eq!(issues[1].author, "");
    assert_eq!(issues[0].comments[0].author, "dana");
    assert_eq!(issues[1].body, "");
    assert!(
        !t.sent().iter().any(|r| r.url.contains("/issues/13/")),
        "nothing asked about an issue with no comments or blockers"
    );
}

#[test]
fn github_issues_closes_as_completed_or_not_planned_and_comments() {
    let t = Recorded::new()
        .on(
            (Method::Patch, &format!("{REPO}/issues/12")),
            200,
            &json!({"number": 12}),
        )
        .on(
            (Method::Post, &format!("{REPO}/issues/12/comments")),
            201,
            &json!({"id": 5}),
        );
    let gh = github(&t);
    gh.set_state("GH-12", TrackerState::Done).unwrap();
    gh.set_state("GH-12", TrackerState::Canceled).unwrap();
    gh.comment("GH-12", "Done in #20.").unwrap();
    let bodies: Vec<serde_json::Value> = t.sent().into_iter().map(|r| r.body.unwrap()).collect();
    assert_eq!(
        bodies,
        [
            json!({"state": "closed", "state_reason": "completed"}),
            json!({"state": "closed", "state_reason": "not_planned"}),
            json!({"body": "Done in #20."})
        ]
    );
    assert!(
        gh.comment("ACME-1", "x").is_err(),
        "a key that is not GH-<n>"
    );
}

#[test]
fn linear_starts_an_issue_by_moving_it_to_the_teams_first_started_state_and_writing_no_assignee() {
    let t = Recorded::new()
        .on_body(
            LINEAR,
            "query States",
            &json!({"data": {"workflowStates": {"nodes": [
                {"id": "st-review", "position": 2.0}, {"id": "st-progress", "position": 1.0}
            ]}}}),
        )
        .on_body(
            LINEAR,
            "query IssueId",
            &json!({"data": {"issue": {"id": "uuid-1"}}}),
        )
        .on_body(
            LINEAR,
            "mutation UpdateState",
            &json!({"data": {"issueUpdate": {"success": true}}}),
        );
    linear(&t).start("ACME-1").unwrap();
    let sent: Vec<serde_json::Value> = t.sent().into_iter().map(|r| r.body.unwrap()).collect();
    let query = |b: &serde_json::Value| b["query"].as_str().unwrap().to_owned();
    assert_eq!(
        sent[0]["variables"],
        json!({"team": "ACME", "type": "started"})
    );
    // A person may assign themselves between any read and the update; an update that carries
    // no assignee cannot replace them (AC-081).
    let updates: Vec<&serde_json::Value> = sent
        .iter()
        .filter(|b| query(b).starts_with("mutation"))
        .collect();
    assert_eq!(updates.len(), 1, "one update: {sent:?}");
    assert!(query(updates[0]).contains("mutation UpdateState"));
    assert!(
        !query(updates[0]).contains("assignee"),
        "the update sends no assignee field: {}",
        query(updates[0])
    );
    assert_eq!(
        updates[0]["variables"],
        json!({"id": "uuid-1", "state": "st-progress"})
    );
}

#[test]
fn github_issues_starts_an_issue_by_assigning_the_token_owner() {
    let t = Recorded::new()
        .on(
            (Method::Get, "https://api.test/user"),
            200,
            &json!({"login": "shin", "id": 7}),
        )
        .on(
            (Method::Post, &format!("{REPO}/issues/12/assignees")),
            201,
            &json!({"number": 12}),
        );
    github(&t).start("GH-12").unwrap();
    let sent = t.sent();
    assert_eq!(
        sent.last().unwrap().body,
        Some(json!({"assignees": ["shin"]}))
    );
}

#[test]
fn github_reads_each_issues_parent_and_sub_issues_from_the_issue_list_alone() {
    // GitHub answers with the repository's canonical casing, which can differ from the configured `acme`.
    let canonical = "https://api.test/repos/Acme/storefront";
    let t = Recorded::new().on((Method::Get, &format!("{REPO}/issues?state=open&per_page=100")), 200, &json!([
        {"repository_url": canonical, "number": 20, "title": "Checkout", "html_url": "https://github.com/acme/storefront/issues/20",
         "state": "open", "issue_dependencies_summary": {"blocked_by": 0},
         "sub_issues_summary": {"total": 2, "completed": 2, "percent_completed": 100}},
        {"repository_url": canonical, "number": 21, "title": "Cart", "html_url": "https://github.com/acme/storefront/issues/21",
         "state": "open", "issue_dependencies_summary": {"blocked_by": 0},
         "parent_issue_url": "https://api.test/repos/Acme/storefront/issues/20",
         "sub_issues_summary": {"total": 0, "completed": 0, "percent_completed": 0}},
        {"repository_url": canonical, "number": 22, "title": "Payments", "html_url": "https://github.com/acme/storefront/issues/22",
         "state": "open", "issue_dependencies_summary": {"blocked_by": 0},
         "parent_issue_url": "https://api.test/repos/acme/other/issues/5"},
        {"repository_url": canonical, "number": 23, "title": "Receipts", "html_url": "https://github.com/acme/storefront/issues/23",
         "state": "open", "issue_dependencies_summary": {"blocked_by": 0},
         "parent_issue_url": null}
    ]));
    let issues = github(&t).open_issues().unwrap();
    let parents: Vec<Option<&str>> = issues.iter().map(|i| i.parent.as_deref()).collect();
    assert_eq!(
        parents,
        [
            None,
            Some("GH-20"),
            Some("https://api.test/repos/acme/other/issues/5"),
            None
        ],
        "a parent in the same repository is its key; one elsewhere keeps its URL, which no read key equals"
    );
    let has_sub_issues: Vec<bool> = issues.iter().map(|i| i.has_sub_issues).collect();
    assert_eq!(
        has_sub_issues,
        [true, false, false, false],
        "sub-issues that are all closed still count; a missing summary is none"
    );
    let sent = t.sent();
    assert_eq!(sent.len(), 1, "only the list is read: {sent:?}");
    assert_eq!(sent[0].method, Method::Get);
}

#[test]
fn linear_reads_each_issues_parent_and_sub_issues_from_one_25_issue_page() {
    let issue = |key: &str, parent: serde_json::Value, position: serde_json::Value, children| {
        let mut issue = linear_issue(key, &json!([]));
        issue["parent"] = parent;
        issue["subIssueSortOrder"] = position;
        issue["children"] = json!({"nodes": children});
        issue
    };
    let t = Recorded::new().on_body(
        LINEAR,
        "query OpenIssues",
        &json!({"data": {"issues": {
            "nodes": [
                issue("ACME-20", json!({"identifier": "ACME-10"}), json!(1.0), json!([{"identifier": "ACME-30"}])),
                issue("ACME-21", serde_json::Value::Null, serde_json::Value::Null, json!([])),
                issue("ACME-22", serde_json::Value::Null, json!(2.5), json!([]))
            ],
            "pageInfo": {"hasNextPage": false, "endCursor": null}
        }}}),
    );
    let issues = linear(&t).open_issues().unwrap();
    let parents: Vec<Option<&str>> = issues.iter().map(|i| i.parent.as_deref()).collect();
    assert_eq!(
        parents,
        [Some("ACME-10"), None, Some("")],
        "a position without a parent is a parent the key cannot see, named by no read key"
    );
    let has_sub_issues: Vec<bool> = issues.iter().map(|i| i.has_sub_issues).collect();
    assert_eq!(has_sub_issues, [true, false, false]);
    let sent = t.sent();
    assert_eq!(sent.len(), 1, "one request for the page: {sent:?}");
    let query = sent[0].body.as_ref().unwrap()["query"].as_str().unwrap();
    for selection in [
        "issues(first: 25,",
        "parent { identifier }",
        "subIssueSortOrder",
        "children(first: 1, includeArchived: true) { nodes { identifier } }",
    ] {
        assert!(
            query.contains(selection),
            "{selection} missing from {query}"
        );
    }
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01";
const UPLOAD: &str = "https://github.com/user-attachments/assets/A";
const SIGNED: &str = "https://private-user-images.githubusercontent.com/1/a.png?jwt=x&y=1";

/// GitHub's Markdown rendering of `UPLOAD`, only its image source signed.
fn rendered_upload() -> Vec<u8> {
    br#"<p><img src="https://private-user-images.githubusercontent.com/1/a.png?jwt=x&amp;y=1" alt="" style="max-width: 100%;"></p>"#.to_vec()
}

#[test]
fn github_reaches_an_upload_only_through_the_signed_link_its_markdown_api_gives() {
    let t = Recorded::new()
        .on_bytes(
            (Method::Post, "https://api.test/markdown"),
            &[("content-type", "text/html;charset=utf-8")],
            &rendered_upload(),
        )
        .on_bytes((Method::Get, SIGNED), &[("content-type", "image/png")], PNG);

    let image = github(&t).image(UPLOAD);

    let image = image.unwrap().unwrap();
    assert_eq!(image.content_type, "image/png");
    assert_eq!(image.bytes, PNG);
    let sent = t.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        (sent[0].method, sent[0].url.as_str()),
        (Method::Post, "https://api.test/markdown")
    );
    assert!(
        sent[0]
            .headers
            .contains(&("authorization".into(), "Bearer tok".into()))
    );
    assert_eq!(
        sent[0].body,
        Some(
            json!({"text": format!("![]({UPLOAD})"), "mode": "gfm", "context": "acme/storefront"})
        )
    );
    assert_eq!(
        (sent[1].method, sent[1].url.as_str()),
        (Method::Get, SIGNED)
    );
    assert!(
        sent[1]
            .headers
            .iter()
            .all(|(name, _)| name != "authorization")
    );
    assert_eq!(
        sent[1].limit,
        Some(ovenspring_integrations::image::MAX_BYTES)
    );
}

#[test]
fn github_markdown_without_a_signed_link_is_an_error_and_downloads_nothing() {
    let t = Recorded::new().on_bytes(
        (Method::Post, "https://api.test/markdown"),
        &[],
        br#"<p><img src="https://camo.githubusercontent.com/x" alt=""></p>"#,
    );

    let image = github(&t).image(UPLOAD);

    assert!(matches!(image, Some(Err(HttpError::Decode(_)))));
    assert_eq!(t.sent().len(), 1);
}

#[test]
fn github_signed_link_answering_a_sign_in_page_is_an_error() {
    let t = Recorded::new()
        .on_bytes(
            (Method::Post, "https://api.test/markdown"),
            &[],
            &rendered_upload(),
        )
        .on_bytes(
            (Method::Get, SIGNED),
            &[("content-type", "image/png")],
            b"<html>Sign in to GitHub</html>",
        );

    let image = github(&t).image(UPLOAD);

    assert!(
        matches!(image, Some(Err(HttpError::Decode(_)))),
        "{image:?}"
    );
    let sent = t.sent();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(
        (sent[1].method, sent[1].url.as_str()),
        (Method::Get, SIGNED)
    );
}

#[test]
fn github_sends_nothing_for_a_link_off_its_upload_host() {
    for link in ["https://example.com/a.png", "https://uploads.linear.app/x"] {
        let t = Recorded::new();

        let image = github(&t).image(link);

        assert_eq!(image, None, "{link}");
        assert!(t.sent().is_empty(), "{link}");
    }
}

#[test]
fn linear_sends_nothing_for_a_link_off_its_upload_host() {
    for link in [
        "https://example.com/a.png",
        "https://github.com/user-attachments/assets/A",
    ] {
        let t = Recorded::new();

        let image = linear(&t).image(link);

        assert_eq!(image, None, "{link}");
        assert!(t.sent().is_empty(), "{link}");
    }
}
