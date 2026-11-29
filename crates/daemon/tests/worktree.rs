//! Worktrees under the state directory, against a real git repository.
#![cfg_attr(
    test,
    allow(clippy::unwrap_used, clippy::expect_used, reason = "tests fail loudly")
)]

use std::path::Path;
use std::process::Command;

use ovenspring_daemon::worktree::{branch_tip, delete_branch, ensure, ensure_detached, unregister};
use ovenspring_store::Store;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A repository with a bare `origin` holding one commit on `main`.
fn repo(dir: &Path) -> std::path::PathBuf {
    let origin = dir.join("origin.git");
    let repo = dir.join("repo");
    git(
        dir,
        &[
            "init",
            "-q",
            "--bare",
            "-b",
            "main",
            origin.to_str().unwrap(),
        ],
    );
    git(
        dir,
        &[
            "clone",
            "-q",
            origin.to_str().unwrap(),
            repo.to_str().unwrap(),
        ],
    );
    git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "start",
        ],
    );
    git(&repo, &["push", "-q", "origin", "HEAD:main"]);
    repo
}

// Behavior: the state directory that held the worktrees is moved aside (or deleted) while git
//     still has them registered -> the next launch creates them again at the same paths.
// @lane: integration
#[test]
fn worktrees_of_a_state_directory_moved_aside_are_created_again() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let state = dir.path().join("state");
    let store = Store::open(&state).unwrap();
    // `ensure_detached` checks out `origin/main`; its callers fetch it first.
    git(&repo, &["fetch", "-q", "origin", "main"]);
    ensure_detached(&repo, &store, "base", "main").unwrap();
    ensure(&repo, &store, "GH-1", "main").unwrap();

    std::fs::rename(&state, dir.path().join("state.aside")).unwrap();

    let store = Store::open(&state).unwrap();
    git(&repo, &["fetch", "-q", "origin", "main"]);
    let base = ensure_detached(&repo, &store, "base", "main").unwrap();
    let issue = ensure(&repo, &store, "GH-1", "main").unwrap();
    assert!(base.join(".git").exists() && issue.join(".git").exists());
}

/// The paths `git worktree list` registers, read whole even when they hold a newline.
fn registered(repo: &Path) -> Vec<std::path::PathBuf> {
    let out = Command::new("git")
        .args(["worktree", "list", "--porcelain", "-z"])
        .current_dir(repo)
        .output()
        .unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .split('\0')
        .filter_map(|f| f.strip_prefix("worktree "))
        .map(|p| Path::new(p).canonicalize().unwrap_or_else(|_| p.into()))
        .collect()
}

// Behavior: a state directory whose path holds a newline; two issues' checkouts are moved off
//     their paths while git still registers both -> only the named checkout's registration goes
//     (the other stale one stays), and its branch can then be deleted.
// @lane: integration
#[test]
fn a_moved_checkout_is_unregistered_alone_under_a_state_path_with_a_newline() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let store = Store::open(dir.path().join("sta\nte")).unwrap();
    let gone = ensure(&repo, &store, "GH-1", "main").unwrap();
    let stale = ensure(&repo, &store, "GH-2", "main").unwrap();
    std::fs::rename(&gone, dir.path().join("aside-1")).unwrap();
    std::fs::rename(&stale, dir.path().join("aside-2")).unwrap();
    let before = registered(&repo);
    assert!(before.iter().any(|p| p.ends_with("GH-1")), "{before:?}");
    assert!(before.iter().any(|p| p.ends_with("GH-2")), "{before:?}");

    unregister(&repo, &store, "GH-1").unwrap();

    let listed = registered(&repo);
    assert!(listed.iter().any(|p| p.ends_with("GH-2")), "{listed:?}");
    assert!(!listed.iter().any(|p| p.ends_with("GH-1")), "{listed:?}");
    git(&repo, &["branch", "-D", "ovenspring/GH-1"]);
}

// Behavior: a name git does not register (a plain directory, or nothing) -> nothing changes.
// @lane: integration
#[test]
fn unregistering_a_checkout_git_does_not_know_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let store = Store::open(dir.path().join("state")).unwrap();
    let plain = store.worktree("GH-3");
    std::fs::create_dir_all(&plain).unwrap();
    std::fs::write(plain.join("sentinel"), "kept").unwrap();
    let before = registered(&repo);

    unregister(&repo, &store, "GH-3").unwrap();

    assert_eq!(registered(&repo), before);
    assert_eq!(
        std::fs::read_to_string(plain.join("sentinel")).unwrap(),
        "kept"
    );
}

fn commit_in(dir: &Path, message: &str) {
    git(
        dir,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            message,
        ],
    );
}

// Behavior: a branch judged at one tip gets a commit before its deletion -> it is kept, at the new
//     commit, and the deletion is an error; judged at the tip it still has -> it is deleted.
// @lane: integration
#[test]
fn a_branch_is_deleted_only_while_it_points_at_the_tip_it_was_judged_at() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let store = Store::open(dir.path().join("state")).unwrap();
    let checkout = ensure(&repo, &store, "GH-4", "main").unwrap();
    let judged = branch_tip(&repo, "GH-4").unwrap();
    commit_in(&checkout, "made after the judgment");
    let newer = branch_tip(&repo, "GH-4").unwrap();
    std::fs::rename(&checkout, dir.path().join("aside")).unwrap();
    unregister(&repo, &store, "GH-4").unwrap();

    let stale = delete_branch(&repo, "GH-4", &judged);

    assert!(stale.is_err());
    assert_eq!(branch_tip(&repo, "GH-4").as_deref(), Some(newer.as_str()));
    delete_branch(&repo, "GH-4", &newer).unwrap();
    assert_eq!(branch_tip(&repo, "GH-4"), None);
}

// Behavior: the branch is checked out in a worktree still registered -> it is kept, and the
//     deletion is an error.
// @lane: integration
#[test]
fn a_branch_another_worktree_has_checked_out_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let repo = repo(dir.path());
    let store = Store::open(dir.path().join("state")).unwrap();
    ensure(&repo, &store, "GH-5", "main").unwrap();
    let tip = branch_tip(&repo, "GH-5").unwrap();

    let refused = delete_branch(&repo, "GH-5", &tip);

    assert!(refused.is_err());
    assert_eq!(branch_tip(&repo, "GH-5").as_deref(), Some(tip.as_str()));
}
