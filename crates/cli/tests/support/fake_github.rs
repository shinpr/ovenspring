//! An in-memory GitHub over a real bare `origin`: pull request heads are the branches there,
//! checks follow a per-test script by the order commits are pushed, and `merge(pr, sha)` refuses
//! any sha but the head and otherwise merges into the base branch for real.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

use ovenspring_integrations::github::{
    Account, BranchRules, Check, CheckState, Comment, CommentKind, GitHub, GitRemote, MergeOutcome,
    MergeState, NewPull, Permission, Pull, PullState, Review, ReviewDecision, ReviewState,
    Standing,
};
use ovenspring_integrations::http::{HttpError, Unanswered};

/// The checks a pushed commit gets, by the order it was first asked about (0 = first push).
pub type CheckScript = Box<dyn Fn(usize) -> Vec<(String, CheckState)> + Send + Sync>;

/// What GitHub does once a read has answered a pull request merged.
pub type AfterMergeRead = Box<dyn FnOnce(&FakeGitHub) + Send>;

/// A comment to post on a pull request when it opens (on every branch, or only on `branch`).
#[derive(Clone)]
pub struct Planned {
    pub kind: CommentKind,
    pub author: String,
    pub bot: bool,
    pub body: String,
    pub branch: Option<String>,
}

/// A person's Request changes review: its body (empty for none) and its line comments.
pub struct ChangeRequest<'a> {
    pub author: &'a str,
    pub body: &'a str,
    pub lines: &'a [&'a str],
}

/// A review given on a pull request's first head when it opens.
#[derive(Clone)]
pub struct PlannedReview {
    pub branch: String,
    pub author: String,
    pub state: ReviewState,
}

#[derive(Default)]
struct State {
    pulls: Vec<(u64, String, String, PullState)>,
    shas: Vec<String>,
    comments: BTreeMap<u64, Vec<Comment>>,
    reviews: BTreeMap<u64, Vec<Review>>,
    /// The commit each merge created on the base, by pull request.
    merge_commits: BTreeMap<u64, String>,
    /// Each review request GitHub accepted, as `request_reviewers` logs it, with the pull
    /// request's head on `origin` when it arrived.
    review_requests: Vec<(String, String)>,
    next_id: u64,
}

pub struct FakeGitHub {
    origin: PathBuf,
    /// The token owner's login.
    pub viewer: String,
    /// The token owner's account id; 12345678 unless a test sets another.
    pub viewer_id: u64,
    /// The connected `origin` URL `git_remote()` returns: the `origin` path given to `new`.
    pub remote: String,
    pub rules: BranchRules,
    /// Approving reviews a rule requires; GitHub reports the shortfall as the review decision.
    pub approvals_required: usize,
    /// Checks classic protection requires, which the factory's token cannot read from the branch
    /// rules; GitHub blocks the merge until each succeeds.
    pub unreadable_required: Vec<String>,
    pub permissions: BTreeMap<String, Permission>,
    pub on_open: Vec<Planned>,
    pub reviews_on_open: Vec<PlannedReview>,
    /// Approvals given on an earlier head are dismissed, as the branch rule does.
    pub dismiss_stale: bool,
    /// Runs once, when the next merge call arrives, before GitHub answers it.
    pub before_merge: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// The base's up-to-date rule: while set, `standing` reports a head that lacks its pull
    /// request's target head as `Behind`, and `merge` refuses it.
    pub up_to_date: std::sync::atomic::AtomicBool,
    /// What `standing` reports for these heads, whatever else holds.
    pub forced_merge_state: Mutex<BTreeMap<String, MergeState>>,
    /// Heads whose every check reports pending, whatever the check script says.
    pub pending_heads: Mutex<BTreeSet<String>>,
    /// Runs once, right after a read of a pull request answers it merged: what GitHub does next,
    /// once the factory has seen the merge.
    pub after_merge_read: Mutex<Option<AfterMergeRead>>,
    pub actions_check: Mutex<Option<Check>>,
    checks: CheckScript,
    state: Mutex<State>,
    /// Makes the next `open_pull` fail as if GitHub were unreachable.
    pub fail_next_open: std::sync::atomic::AtomicBool,
    /// Makes the next `request_reviewers` answer HTTP 502.
    pub fail_next_review_request: std::sync::atomic::AtomicBool,
    /// While set, every call fails as if GitHub could not be reached.
    pub unreachable: std::sync::atomic::AtomicBool,
    /// While set, reading a pull request answers HTTP 502, while other calls still answer.
    pub failing_pull_reads: std::sync::atomic::AtomicBool,
    /// While set, replying to a comment is refused (HTTP 403).
    pub refuse_replies: std::sync::atomic::AtomicBool,
    /// While set, reading the token's account is refused (HTTP 401), as for a revoked token.
    pub refuse_viewer: std::sync::atomic::AtomicBool,
    /// While set, reading the token's account fails as if GitHub could not be reached, while
    /// every other call answers.
    pub viewer_unreachable: std::sync::atomic::AtomicBool,
    /// The token `git_remote()` authenticates with.
    pub token: String,
    /// While set, reading the pull request of this branch is refused (HTTP 403).
    pub refuse_pull_of: Mutex<Option<String>>,
    /// While set, a merged pull request reads without `merge_commit_sha`.
    pub omit_merge_commit: std::sync::atomic::AtomicBool,
    /// While set, a merge squashes: its commit has the base as its only parent.
    pub squash: std::sync::atomic::AtomicBool,
    /// While set, deleting a branch is refused (HTTP 403).
    pub refuse_branch_deletes: std::sync::atomic::AtomicBool,
    /// While set, a pull request reads with this head, as GitHub does for a moment after a push.
    pub stale_head: Mutex<Option<String>>,
    /// Every call, as `name args`.
    pub calls: Mutex<Vec<String>>,
}

fn bare(origin: &PathBuf, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(origin)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

impl FakeGitHub {
    pub fn new(origin: PathBuf, rules: BranchRules, checks: CheckScript) -> FakeGitHub {
        FakeGitHub {
            remote: origin.to_string_lossy().into_owned(),
            origin,
            viewer: "factory-bot".into(),
            viewer_id: 12_345_678,
            rules,
            approvals_required: 0,
            unreadable_required: Vec::new(),
            permissions: BTreeMap::new(),
            on_open: Vec::new(),
            reviews_on_open: Vec::new(),
            dismiss_stale: false,
            before_merge: Mutex::new(None),
            up_to_date: std::sync::atomic::AtomicBool::new(false),
            forced_merge_state: Mutex::new(BTreeMap::new()),
            pending_heads: Mutex::new(BTreeSet::new()),
            after_merge_read: Mutex::new(None),
            fail_next_open: std::sync::atomic::AtomicBool::new(false),
            fail_next_review_request: std::sync::atomic::AtomicBool::new(false),
            unreachable: std::sync::atomic::AtomicBool::new(false),
            failing_pull_reads: std::sync::atomic::AtomicBool::new(false),
            refuse_replies: std::sync::atomic::AtomicBool::new(false),
            refuse_viewer: std::sync::atomic::AtomicBool::new(false),
            viewer_unreachable: std::sync::atomic::AtomicBool::new(false),
            token: "test-token".into(),
            refuse_pull_of: Mutex::new(None),
            omit_merge_commit: std::sync::atomic::AtomicBool::new(false),
            squash: std::sync::atomic::AtomicBool::new(false),
            refuse_branch_deletes: std::sync::atomic::AtomicBool::new(false),
            stale_head: Mutex::new(None),
            actions_check: Mutex::default(),
            checks,
            state: Mutex::new(State {
                next_id: 1,
                ..State::default()
            }),
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Records this fake's account for its token in `store`, as a saved connection leaves it, so
    /// launches start while `GET /user` is out of reach from the daemon's first pass.
    pub fn record_account(&self, store: &ovenspring_store::Store) {
        ovenspring_daemon::token_account::TokenAccount::new(self.git_remote(), &self.account())
            .record(store)
            .unwrap();
    }

    /// The account `viewer` answers for.
    fn account(&self) -> Account {
        Account {
            login: self.viewer.clone(),
            id: self.viewer_id,
        }
    }

    fn call(&self, what: String) {
        self.calls.lock().unwrap().push(what);
    }

    /// What GitHub decides of the reviews: approvals against `approvals_required`.
    fn decision(&self, number: u64) -> Result<ReviewDecision, HttpError> {
        let mut latest: BTreeMap<String, ReviewState> = BTreeMap::new();
        for r in self.reviews(number)? {
            if matches!(
                r.state,
                ReviewState::Approved | ReviewState::ChangesRequested | ReviewState::Dismissed
            ) {
                latest.insert(r.author, r.state);
            }
        }
        let approved = latest
            .values()
            .filter(|s| **s == ReviewState::Approved)
            .count();
        Ok(
            if latest.values().any(|s| *s == ReviewState::ChangesRequested) {
                ReviewDecision::ChangesRequested
            } else if approved < self.approvals_required {
                ReviewDecision::Required
            } else if self.approvals_required == 0 {
                ReviewDecision::NotRequired
            } else {
                ReviewDecision::Approved
            },
        )
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// Each review request GitHub accepted, as `request_reviewers <pull request> <logins>`, with
    /// the pull request's head on `origin` when it arrived.
    pub fn review_requests(&self) -> Vec<(String, String)> {
        self.state.lock().unwrap().review_requests.clone()
    }

    /// Replies sent, as `reply <pull request> <comment key> <body>`.
    pub fn replies(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|c| c.starts_with("reply "))
            .collect()
    }

    fn head(&self, branch: &str) -> String {
        bare(
            &self.origin,
            &["rev-parse", &format!("refs/heads/{branch}")],
        )
        .unwrap_or_default()
    }

    fn pull_of(&self, number: u64) -> Result<Pull, HttpError> {
        if self
            .failing_pull_reads
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(HttpError::Transient {
                why: Unanswered::ServerError,
                status: Some(502),
                message: format!("GET pulls/{number}: HTTP 502"),
            });
        }
        let st = self.state.lock().unwrap();
        let (n, head, base, state) = st
            .pulls
            .iter()
            .find(|p| p.0 == number)
            .cloned()
            .ok_or_else(|| HttpError::Decode(format!("no pull {number}")))?;
        let merge_commit_sha = st.merge_commits.get(&number).cloned().filter(|_| {
            !self
                .omit_merge_commit
                .load(std::sync::atomic::Ordering::SeqCst)
        });
        drop(st);
        // As GitHub does, `refs/pull/<n>/head` follows the head while its branch exists and keeps
        // the last one after the branch is deleted.
        let kept = format!("refs/pull/{n}/head");
        let head_sha = match self.head(&head) {
            sha if sha.is_empty() => bare(&self.origin, &["rev-parse", &kept]).unwrap_or_default(),
            sha => {
                bare(&self.origin, &["update-ref", &kept, &sha]).unwrap();
                sha
            }
        };
        let base_sha = self.head(&base);
        let mergeable = bare(
            &self.origin,
            &["merge-tree", "--write-tree", &base_sha, &head_sha],
        )
        .is_ok();
        Ok(Pull {
            number: n,
            url: format!("https://github.test/acme/storefront/pull/{n}"),
            head_sha,
            state,
            mergeable: Some(mergeable),
            base: Some(base),
            merge_commit_sha,
        })
    }

    /// The number of the pull request opened from `head`.
    pub fn pull_from(&self, head: &str) -> u64 {
        let st = self.state.lock().unwrap();
        st.pulls.iter().find(|p| p.1 == head).unwrap().0
    }

    /// A pull request the factory opened before (for restart tests). Returns its number.
    pub fn add_pull(&self, head: &str, base: &str) -> u64 {
        let mut st = self.state.lock().unwrap();
        let number = st.pulls.len() as u64 + 1;
        st.pulls
            .push((number, head.into(), base.into(), PullState::Open));
        number
    }

    /// Someone changes the pull request's target branch on GitHub.
    pub fn retarget(&self, number: u64, base: &str) {
        let mut st = self.state.lock().unwrap();
        if let Some(p) = st.pulls.iter_mut().find(|p| p.0 == number) {
            p.2 = base.into();
        }
    }

    /// Someone reopens a closed pull request on GitHub.
    pub fn reopen(&self, number: u64) {
        let mut st = self.state.lock().unwrap();
        if let Some(p) = st.pulls.iter_mut().find(|p| p.0 == number) {
            p.3 = PullState::Open;
        }
    }

    /// Whether `head` lacks the head of the pull request's target, under the up-to-date rule.
    fn out_of_date(&self, pull: &Pull) -> bool {
        let base = self.head(pull.base.as_deref().unwrap_or_default());
        self.up_to_date.load(std::sync::atomic::Ordering::SeqCst)
            && bare(
                &self.origin,
                &["merge-base", "--is-ancestor", &base, &pull.head_sha],
            )
            .is_err()
    }

    /// The owner merges the pull request on GitHub, outside the factory.
    pub fn merge_as_owner(&self, number: u64) {
        let head = self.pull_of(number).unwrap().head_sha;
        let before = self.calls.lock().unwrap().len();
        self.merge(number, &head).unwrap();
        self.calls.lock().unwrap().truncate(before);
    }

    /// Someone closes the pull request on GitHub without merging it.
    pub fn close_as_owner(&self, number: u64) {
        let mut st = self.state.lock().unwrap();
        if let Some(p) = st.pulls.iter_mut().find(|p| p.0 == number) {
            p.3 = PullState::Closed;
        }
    }

    /// `author`, with write access, comments on a line of the pull request.
    pub fn comment(&self, number: u64, author: &str, body: &str) {
        let mut st = self.state.lock().unwrap();
        let id = st.next_id;
        st.next_id += 1;
        st.comments.entry(number).or_default().push(Comment {
            kind: CommentKind::ReviewComment,
            id,
            author: author.into(),
            author_is_bot: false,
            body: body.into(),
            path: Some("src/orders.ts".into()),
            line: Some(1),
            url: format!("https://github.test/acme/storefront/pull/{number}#c{id}"),
            change_request: None,
        });
    }

    /// Replaces the text of the comment `key` on the pull request, as a person editing it.
    pub fn edit_comment(&self, number: u64, key: &str, body: &str) {
        let mut st = self.state.lock().unwrap();
        let comment = st
            .comments
            .get_mut(&number)
            .and_then(|cs| cs.iter_mut().find(|c| c.key() == key))
            .unwrap_or_else(|| panic!("no {key} on #{number}"));
        comment.body = body.into();
    }

    /// Adds `comment` to the pull request, marked as part of the Request changes review
    /// `change_request` when it names one, as the GitHub client marks it. Returns its id.
    pub fn add_comment(&self, number: u64, comment: &Planned, change_request: Option<u64>) -> u64 {
        let mut st = self.state.lock().unwrap();
        let id = st.next_id;
        st.next_id += 1;
        let on_line = comment.kind == CommentKind::ReviewComment;
        st.comments.entry(number).or_default().push(Comment {
            kind: comment.kind,
            id,
            author: comment.author.clone(),
            author_is_bot: comment.bot,
            body: comment.body.clone(),
            path: on_line.then(|| "src/orders.ts".into()),
            line: on_line.then_some(1),
            url: format!("https://github.test/acme/storefront/pull/{number}#c{id}"),
            change_request,
        });
        id
    }

    /// A person requests changes on the pull request's current head: a line comment for each of
    /// the request's `lines`, then the review's body unless it is empty, each part of the review.
    /// Returns the review's id.
    pub fn request_changes(&self, number: u64, request: &ChangeRequest<'_>) -> u64 {
        let head = self.pull_of(number).map(|p| p.head_sha).ok();
        let review = {
            let mut st = self.state.lock().unwrap();
            let id = st.next_id;
            st.next_id += 1;
            st.reviews.entry(number).or_default().push(Review {
                id,
                author: request.author.into(),
                author_is_bot: false,
                state: ReviewState::ChangesRequested,
                commit_id: head,
                body: request.body.into(),
            });
            id
        };
        for line in request.lines {
            let comment = Planned {
                kind: CommentKind::ReviewComment,
                author: request.author.into(),
                bot: false,
                body: (*line).into(),
                branch: None,
            };
            self.add_comment(number, &comment, Some(review));
        }
        if !request.body.is_empty() {
            let mut st = self.state.lock().unwrap();
            st.comments.entry(number).or_default().push(Comment {
                kind: CommentKind::Review,
                id: review,
                author: request.author.into(),
                author_is_bot: false,
                body: request.body.into(),
                path: None,
                line: None,
                url: format!("https://github.test/acme/storefront/pull/{number}#r{review}"),
                change_request: Some(review),
            });
        }
        review
    }

    /// Adds a review as `author` on the pull request's current head.
    pub fn review(&self, number: u64, author: &str, state: ReviewState) {
        let head = self.pull_of(number).map(|p| p.head_sha).ok();
        let mut st = self.state.lock().unwrap();
        let id = st.next_id;
        st.next_id += 1;
        st.reviews.entry(number).or_default().push(Review {
            id,
            author: author.into(),
            author_is_bot: false,
            state,
            commit_id: head,
            body: String::new(),
        });
    }
}

impl FakeGitHub {
    fn reachable(&self) -> Result<(), HttpError> {
        if self.unreachable.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(HttpError::transient(
                Unanswered::NoConnection,
                "connection refused".into(),
            ));
        }
        Ok(())
    }
}

impl GitHub for FakeGitHub {
    fn viewer(&self) -> Result<Account, HttpError> {
        self.call("viewer".into());
        self.reachable()?;
        if self
            .viewer_unreachable
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(HttpError::transient(
                Unanswered::NoConnection,
                "connection refused".into(),
            ));
        }
        if self.refuse_viewer.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(HttpError::Status {
                method: "GET",
                url: "https://api.github.test/user".into(),
                status: 401,
                message: "Bad credentials".into(),
            });
        }
        Ok(self.account())
    }

    fn git_remote(&self) -> GitRemote<'_> {
        GitRemote {
            url: &self.remote,
            token: &self.token,
        }
    }

    fn open_pull_for_branch(&self, branch: &str) -> Result<Option<Pull>, HttpError> {
        self.call(format!("open_pull_for_branch {branch}"));
        let n = self
            .state
            .lock()
            .unwrap()
            .pulls
            .iter()
            .find(|p| p.1 == branch && p.3 == PullState::Open)
            .map(|p| p.0);
        n.map(|n| self.pull_of(n)).transpose()
    }

    fn pull(&self, number: u64) -> Result<Pull, HttpError> {
        let refused = self.refuse_pull_of.lock().unwrap().clone();
        let branch = self
            .state
            .lock()
            .unwrap()
            .pulls
            .iter()
            .find(|p| p.0 == number)
            .map(|p| p.1.clone());
        if refused.is_some() && refused == branch {
            return Err(HttpError::Status {
                method: "GET",
                url: format!("https://api.github.test/repos/acme/storefront/pulls/{number}"),
                status: 403,
                message: "Resource not accessible by integration".into(),
            });
        }
        let mut pull = self.pull_of(number)?;
        if let Some(head) = self.stale_head.lock().unwrap().clone() {
            pull.head_sha = head;
        }
        if pull.state == PullState::Merged {
            let next = self.after_merge_read.lock().unwrap().take();
            if let Some(next) = next {
                next(self);
            }
        }
        Ok(pull)
    }

    fn open_pull(&self, new: &NewPull<'_>) -> Result<Pull, HttpError> {
        self.call(format!("open_pull {} -> {}", new.head, new.base));
        self.reachable()?;
        if self
            .fail_next_open
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(HttpError::transient(
                Unanswered::NoConnection,
                "connection refused".into(),
            ));
        }
        let number = {
            let mut st = self.state.lock().unwrap();
            let number = st.pulls.len() as u64 + 1;
            st.pulls
                .push((number, new.head.into(), new.base.into(), PullState::Open));
            for p in self
                .on_open
                .iter()
                .filter(|p| p.branch.as_deref().is_none_or(|b| b == new.head))
            {
                let id = st.next_id;
                st.next_id += 1;
                st.comments.entry(number).or_default().push(Comment {
                    kind: p.kind,
                    id,
                    author: p.author.clone(),
                    author_is_bot: p.bot,
                    body: p.body.clone(),
                    path: Some("src/orders.ts".into()),
                    line: Some(1),
                    url: format!("https://github.test/acme/storefront/pull/{number}#c{id}"),
                    change_request: None,
                });
            }
            number
        };
        for r in self.reviews_on_open.iter().filter(|r| r.branch == new.head) {
            self.review(number, &r.author, r.state);
        }
        self.pull_of(number)
    }

    fn branch_head(&self, branch: &str) -> Result<String, HttpError> {
        Ok(self.head(branch))
    }

    fn checks(&self, sha: &str) -> Result<Vec<Check>, HttpError> {
        if let Some(check) = self.actions_check.lock().unwrap().clone() {
            return Ok(vec![check]);
        }
        let nth = {
            let mut st = self.state.lock().unwrap();
            if let Some(i) = st.shas.iter().position(|s| s == sha) {
                i
            } else {
                st.shas.push(sha.into());
                st.shas.len() - 1
            }
        };
        let pending = self.pending_heads.lock().unwrap().contains(sha);
        Ok((self.checks)(nth)
            .into_iter()
            .map(|(name, state)| Check {
                actions_job: None,
                name,
                state: if pending { CheckState::Pending } else { state },
                url: Some(format!("https://ci.test/{sha}")),
            })
            .collect())
    }

    fn rerun_job(&self, job: u64) -> Result<(), HttpError> {
        self.call(format!("rerun {job}"));
        Ok(())
    }

    fn branch_rules(&self, _branch: &str) -> Result<BranchRules, HttpError> {
        Ok(self.rules.clone())
    }

    fn reviews(&self, number: u64) -> Result<Vec<Review>, HttpError> {
        let head = self.pull_of(number).map(|p| p.head_sha).ok();
        let mut reviews = self
            .state
            .lock()
            .unwrap()
            .reviews
            .get(&number)
            .cloned()
            .unwrap_or_default();
        if self.dismiss_stale {
            for r in &mut reviews {
                if r.state == ReviewState::Approved && r.commit_id != head {
                    r.state = ReviewState::Dismissed;
                }
            }
        }
        Ok(reviews)
    }

    fn standing(&self, number: u64) -> Result<Standing, HttpError> {
        let review = self.decision(number)?;
        let pull = self.pull_of(number)?;
        let head = pull.head_sha.clone();
        if let Some(forced) = self.forced_merge_state.lock().unwrap().get(&head) {
            return Ok(Standing {
                review,
                merge: *forced,
            });
        }
        let checks = self.checks(&head)?;
        let checks_missing = self.unreadable_required.iter().any(|name| {
            !checks
                .iter()
                .any(|c| &c.name == name && c.state == CheckState::Success)
        });
        // As observed on GitHub, another blocker is reported as `Blocked` before staleness.
        let merge = if review == ReviewDecision::Required || checks_missing {
            MergeState::Blocked
        } else if self.out_of_date(&pull) {
            MergeState::Behind
        } else {
            MergeState::Allowed
        };
        Ok(Standing { review, merge })
    }

    /// As the GitHub client returns them: a review whose body is empty is left out.
    fn comments(&self, number: u64) -> Result<Vec<Comment>, HttpError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .comments
            .get(&number)
            .into_iter()
            .flatten()
            .filter(|c| c.kind != CommentKind::Review || !c.body.trim().is_empty())
            .cloned()
            .collect())
    }

    fn permission(&self, login: &str) -> Result<Permission, HttpError> {
        self.call(format!("permission {login}"));
        Ok(self
            .permissions
            .get(login)
            .copied()
            .unwrap_or(Permission::None))
    }

    fn reply(&self, number: u64, to: &Comment, body: &str) -> Result<(), HttpError> {
        if self
            .refuse_replies
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(HttpError::Status {
                method: "POST",
                url: format!(
                    "https://api.github.test/repos/acme/storefront/pulls/{number}/comments"
                ),
                status: 403,
                message: "Resource not accessible by integration".into(),
            });
        }
        self.call(format!("reply {number} {} {body}", to.key()));
        Ok(())
    }

    fn request_reviewers(&self, number: u64, logins: &[String]) -> Result<(), HttpError> {
        let call = format!("request_reviewers {number} {}", logins.join(","));
        let head = self.pull_of(number).map(|p| p.head_sha).unwrap_or_default();
        self.call(call.clone());
        if self
            .fail_next_review_request
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(HttpError::Transient {
                why: Unanswered::ServerError,
                status: Some(502),
                message: format!("POST pulls/{number}/requested_reviewers: HTTP 502"),
            });
        }
        // GitHub refuses the whole request when it names someone without access to the repository.
        if logins.iter().any(|l| {
            self.permissions
                .get(l)
                .is_none_or(|p| *p == Permission::None)
        }) {
            return Err(HttpError::Status {
                method: "POST",
                url: format!(
                    "https://api.github.test/repos/acme/storefront/pulls/{number}/requested_reviewers"
                ),
                status: 422,
                message: "Reviews may only be requested from collaborators.".into(),
            });
        }
        self.state
            .lock()
            .unwrap()
            .review_requests
            .push((call, head));
        Ok(())
    }

    fn set_pull_body(&self, number: u64, body: &str) -> Result<(), HttpError> {
        self.call(format!("set_pull_body {number} {body}"));
        Ok(())
    }

    fn close_pull(&self, number: u64) -> Result<(), HttpError> {
        self.call(format!("close_pull {number}"));
        self.close_as_owner(number);
        Ok(())
    }

    fn delete_branch(&self, branch: &str) -> Result<(), HttpError> {
        self.call(format!("delete_branch {branch}"));
        if self
            .refuse_branch_deletes
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(HttpError::Status {
                method: "DELETE",
                url: format!(
                    "https://api.github.test/repos/acme/storefront/git/refs/heads/{branch}"
                ),
                status: 403,
                message: "Resource not accessible by integration".into(),
            });
        }
        bare(
            &self.origin,
            &["update-ref", "-d", &format!("refs/heads/{branch}")],
        )
        .map(drop)
        .map_err(HttpError::Decode)
    }

    fn merge(&self, number: u64, sha: &str) -> Result<MergeOutcome, HttpError> {
        self.call(format!("merge {number} {sha}"));
        let hook = self.before_merge.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
        let pull = self.pull_of(number)?;
        if pull.head_sha != sha {
            return Ok(MergeOutcome::Refused {
                reason: "Head branch was modified. Review and try the merge again.".into(),
            });
        }
        if self.out_of_date(&pull) {
            return Ok(MergeOutcome::Refused {
                reason: "Head branch is out of date.".into(),
            });
        }
        let base_ref = self
            .state
            .lock()
            .unwrap()
            .pulls
            .iter()
            .find(|p| p.0 == number)
            .map(|p| p.2.clone())
            .unwrap_or_default();
        let base = self.head(&base_ref);
        let tree = bare(&self.origin, &["merge-tree", "--write-tree", &base, sha])
            .map_err(|e| HttpError::Decode(format!("conflict: {e}")))?;
        let tree = tree.lines().next().unwrap_or_default().to_owned();
        let message = format!("Merge pull request #{number}");
        let mut args = vec![
            "-c",
            "user.name=GitHub",
            "-c",
            "user.email=noreply@github.test",
            "commit-tree",
            &tree,
            "-p",
            &base,
        ];
        if !self.squash.load(std::sync::atomic::Ordering::SeqCst) {
            args.extend(["-p", sha]);
        }
        args.extend(["-m", &message]);
        let commit = bare(&self.origin, &args).map_err(HttpError::Decode)?;
        bare(
            &self.origin,
            &["update-ref", &format!("refs/heads/{base_ref}"), &commit],
        )
        .map_err(HttpError::Decode)?;
        let mut st = self.state.lock().unwrap();
        if let Some(p) = st.pulls.iter_mut().find(|p| p.0 == number) {
            p.3 = PullState::Merged;
        }
        st.merge_commits.insert(number, commit.clone());
        Ok(MergeOutcome::Merged { sha: commit })
    }
}

/// A check script where `name` fails on the first pushed commit and everything passes after.
pub fn fails_first(name: &'static str, others: &'static [&'static str]) -> CheckScript {
    Box::new(move |nth| {
        let mut checks: Vec<(String, CheckState)> = others
            .iter()
            .map(|n| ((*n).to_owned(), CheckState::Success))
            .collect();
        checks.push((
            name.to_owned(),
            if nth == 0 {
                CheckState::Failure
            } else {
                CheckState::Success
            },
        ));
        checks
    })
}
