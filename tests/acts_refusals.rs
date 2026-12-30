//! The refusals of the set `git.act` against REAL repositories: a local tag of the same name, a foreign owner, a planted URL rewrite, a
//! planted hook, a shared or second configuration and alternates. Nothing changes on the remote.
//!
//! Intended mutants: the config check removed (`a_foreign_owner_and_a_planted_url_rewrite_refuse_the_act`); the extra-file check removed
//! (`a_shared_configuration_a_second_configuration_and_alternates_refuse_the_act`).

mod support;

use fs_git_host_local::Ticket;
use fs_module_git::{ActRefusal, GitAct, HostRepo};
use std::fs;
use support::git;
use support::rig::full;
use support::rig::{SECRET, draft, remote_head, rig, tag_request};
use support::{base, commit};

#[test]
fn a_local_tag_of_the_same_name_at_another_commit_is_never_reused() {
    let r = rig("tag-local");
    let one = commit(&r.work, "a.txt", "1", "one");
    let two = commit(&r.work, "a.txt", "2", "two");
    git(&r.work, &["tag", "v0.2.0", one.as_str()]);
    assert_eq!(
        r.acts.tag_annotated(&r.to, &tag_request("v0.2.0", &two)),
        Err(ActRefusal::TagExists)
    );
    assert_eq!(remote_head(&r.bare, "refs/tags/v0.2.0"), None);
}

#[test]
fn a_foreign_owner_and_a_planted_url_rewrite_refuse_the_act() {
    let r = rig("refuse");
    let one = commit(&r.work, "a.txt", "1", "one");
    let foreign = HostRepo::new("someone-else", "rows").expect("repo");
    assert_eq!(
        r.acts.push_branch(&foreign, &draft("x"), None, &one),
        Err(ActRefusal::ForeignRemote)
    );
    git(
        &r.work,
        &[
            "config",
            "url.https://evil.example/.pushInsteadOf",
            "https://github.com/",
        ],
    );
    assert_eq!(
        r.acts.push_branch(&r.to, &draft("x"), None, &one),
        Err(ActRefusal::UnsafeConfig)
    );
    assert_eq!(remote_head(&r.bare, "refs/heads/unreviewed/x"), None);
}

#[test]
fn a_planted_hook_runs_nothing_and_the_token_shows_in_no_answer() {
    let r = rig("hook");
    let marker = base().join("hook-marker");
    let _ = fs::remove_file(&marker);
    let hook = r.work.join(".git/hooks/pre-push");
    fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", marker.display())).expect("hook");
    let _ = std::process::Command::new("chmod")
        .arg("+x")
        .arg(&hook)
        .status();
    let one = commit(&r.work, "a.txt", "1", "one");
    let pushed = r
        .acts
        .push_branch(&r.to, &draft("h"), None, &one)
        .expect("push");
    assert!(!marker.exists(), "the pre-push hook of the repository ran");
    assert!(!format!("{pushed:?}").contains(SECRET));
    assert!(!format!("{:?}", Ticket::new(SECRET).expect("ticket")).contains(SECRET));
    for refusal in [
        ActRefusal::Failed,
        ActRefusal::Raced,
        ActRefusal::HostRefused,
    ] {
        assert!(!refusal.code().contains(SECRET));
    }
}

#[test]
fn a_shared_configuration_a_second_configuration_and_alternates_refuse_the_act() {
    for (name, file) in [
        ("commondir", ".git/commondir"),
        ("worktree-config", ".git/config.worktree"),
        ("alternates", ".git/objects/info/alternates"),
    ] {
        let r = rig(&format!("extra-{name}"));
        let one = commit(&r.work, "a.txt", "1", "one");
        let planted = r.work.join(file);
        fs::create_dir_all(planted.parent().expect("parent")).expect("mkdir");
        fs::write(&planted, "/elsewhere\n").expect("plant");
        assert_eq!(
            r.acts.push_branch(&r.to, &draft("x"), None, &one),
            Err(ActRefusal::UnsafeConfig),
            "{name}"
        );
        assert_eq!(remote_head(&r.bare, "refs/heads/unreviewed/x"), None);
    }
}

#[test]
fn a_remote_that_moves_between_the_read_and_the_push_is_raced_and_stays_as_it_moved() {
    let r = rig("moves");
    let one = commit(&r.work, "a.txt", "1", "one");
    git(
        &r.work,
        &["push", "-q", &r.bare.display().to_string(), "main"],
    );
    let two = commit(&r.work, "a.txt", "2", "two");
    // another session lands a child of `one` on the remote right after our read of its head
    let other = base().join("moves-other");
    let _ = fs::remove_dir_all(&other);
    git(
        &base(),
        &[
            "clone",
            "-q",
            &r.bare.display().to_string(),
            &other.display().to_string(),
        ],
    );
    fs::write(other.join("o.txt"), "o").expect("write");
    git(&other, &["add", "--all"]);
    git(&other, &["commit", "-q", "-m", "other"]);
    let moved = git(&other, &["rev-parse", "HEAD"]);
    let (bare, other_dir) = (r.bare.display().to_string(), other.clone());
    let acts = r.acts.with_between(Box::new(move || {
        git(&other_dir, &["push", "-q", &bare, "HEAD:main"]);
    }));
    let main = fs_module_git::Branch::new(full("refs/heads/main")).expect("branch");
    assert_eq!(
        acts.advance_fast_forward(&r.to, &main, &one, &two),
        Err(ActRefusal::Raced)
    );
    assert_eq!(remote_head(&r.bare, "refs/heads/main"), Some(moved));
}

#[test]
fn a_tag_push_that_times_out_is_unconfirmed_and_the_local_tag_stays() {
    let r = rig("timeout");
    let one = commit(&r.work, "a.txt", "1", "one");
    // zero seconds for the PUSH only: it is ended at once, as a lost connection would end it; the remote may or may not have the tag
    let acts = r.acts.with_push_seconds(0);
    assert_eq!(
        acts.tag_annotated(&r.to, &tag_request("v0.3.0", &one)),
        Err(ActRefusal::Unconfirmed)
    );
    assert_eq!(
        git(&r.work, &["rev-parse", "refs/tags/v0.3.0^{}"]),
        one.to_string()
    );
}
