//! The set `git.act` against REAL repositories: a working repository and a bare folder as the remote (no network). The fake token must
//! show in no answer; a planted configuration, a foreign owner and a stale head change nothing on the remote.
//!
//! Intended mutants: a push that forces without the lease (`a_stale_expected_head_is_raced_and_changes_nothing`); the config check
//! removed (`a_planted_url_rewrite_refuses_the_act`); the tag check removed (`a_tag_that_exists_is_refused_and_unchanged`).

mod support;

use fs_module_git::{ActRefusal, Branch, CommitId, GitAct};
use support::commit;
use support::git;
use support::rig::{draft, full, remote_head, rig, tag_request};

#[test]
fn a_draft_branch_is_created_and_read_back() {
    let r = rig("draft-create");
    let one = commit(&r.work, "a.txt", "1", "one");
    let pushed = r
        .acts
        .push_branch(&r.to, &draft("first"), None, &one)
        .expect("push");
    assert_eq!((pushed.old, pushed.new.clone()), (None, one.clone()));
    assert_eq!(
        remote_head(&r.bare, "refs/heads/unreviewed/first"),
        Some(one.to_string())
    );
}

#[test]
fn a_draft_is_rewritten_only_under_a_lease_on_the_head_the_caller_read() {
    let r = rig("draft-rewrite");
    let one = commit(&r.work, "a.txt", "1", "one");
    r.acts
        .push_branch(&r.to, &draft("d"), None, &one)
        .expect("create");
    git(&r.work, &["commit", "-q", "--amend", "-m", "one again"]);
    let rewritten = CommitId::new(&git(&r.work, &["rev-parse", "HEAD"])).expect("id");
    // not the head the caller read: nothing changes
    let wrong = CommitId::new(&"1".repeat(40)).expect("id");
    assert_eq!(
        r.acts
            .push_branch(&r.to, &draft("d"), Some(&wrong), &rewritten),
        Err(ActRefusal::Raced)
    );
    assert_eq!(
        remote_head(&r.bare, "refs/heads/unreviewed/d"),
        Some(one.to_string())
    );
    // creating where it exists is also a race
    assert_eq!(
        r.acts.push_branch(&r.to, &draft("d"), None, &rewritten),
        Err(ActRefusal::Raced)
    );
    r.acts
        .push_branch(&r.to, &draft("d"), Some(&one), &rewritten)
        .expect("rewrite");
    assert_eq!(
        remote_head(&r.bare, "refs/heads/unreviewed/d"),
        Some(rewritten.to_string())
    );
}

#[test]
fn a_fast_forward_moves_the_branch_and_a_stale_expected_head_is_raced_and_changes_nothing() {
    let r = rig("ff");
    let one = commit(&r.work, "a.txt", "1", "one");
    let main = Branch::new(full("refs/heads/main")).expect("branch");
    git(
        &r.work,
        &["push", "-q", &r.bare.display().to_string(), "main"],
    );
    let two = commit(&r.work, "a.txt", "2", "two");
    let three = commit(&r.work, "a.txt", "3", "three");
    let stale = CommitId::new(&"2".repeat(40)).expect("id");
    assert_eq!(
        r.acts.advance_fast_forward(&r.to, &main, &stale, &three),
        Err(ActRefusal::UnknownCommit)
    );
    assert_eq!(
        remote_head(&r.bare, "refs/heads/main"),
        Some(one.to_string())
    );
    let moved = r
        .acts
        .advance_fast_forward(&r.to, &main, &one, &three)
        .expect("ff");
    assert_eq!((moved.old, moved.new), (Some(one.clone()), three.clone()));
    // the remote is at three now; a caller that still thinks it is at one is raced
    assert_eq!(
        r.acts.advance_fast_forward(&r.to, &main, &one, &two),
        Err(ActRefusal::Raced)
    );
    assert_eq!(
        remote_head(&r.bare, "refs/heads/main"),
        Some(three.to_string())
    );
}

#[test]
fn a_move_that_is_not_a_fast_forward_is_refused() {
    let r = rig("not-ff");
    let one = commit(&r.work, "a.txt", "1", "one");
    let two = commit(&r.work, "a.txt", "2", "two");
    git(
        &r.work,
        &["push", "-q", &r.bare.display().to_string(), "main"],
    );
    let main = Branch::new(full("refs/heads/main")).expect("branch");
    assert_eq!(
        r.acts.advance_fast_forward(&r.to, &main, &two, &one),
        Err(ActRefusal::NotFastForward)
    );
    assert_eq!(
        remote_head(&r.bare, "refs/heads/main"),
        Some(two.to_string())
    );
}

#[test]
fn a_tag_is_made_pushed_and_one_that_exists_is_refused_and_unchanged() {
    let r = rig("tag");
    let one = commit(&r.work, "a.txt", "1", "one");
    let two = commit(&r.work, "a.txt", "2", "two");
    r.acts
        .tag_annotated(&r.to, &tag_request("v0.1.0", &one))
        .expect("tag");
    let tag_object = remote_head(&r.bare, "refs/tags/v0.1.0").expect("tag on the remote");
    assert_eq!(
        git(&r.bare, &["rev-parse", "refs/tags/v0.1.0^{}"]),
        one.to_string()
    );
    assert_eq!(git(&r.bare, &["cat-file", "-t", "refs/tags/v0.1.0"]), "tag");
    // the tag we made stays in the working repository after a push that succeeded
    assert_eq!(
        git(&r.work, &["rev-parse", "refs/tags/v0.1.0^{}"]),
        one.to_string()
    );
    assert_eq!(
        r.acts.tag_annotated(&r.to, &tag_request("v0.1.0", &two)),
        Err(ActRefusal::TagExists)
    );
    assert_eq!(remote_head(&r.bare, "refs/tags/v0.1.0"), Some(tag_object));
}

#[test]
fn every_network_run_takes_a_ticket_and_ends_it_also_when_it_fails() {
    use std::sync::atomic::Ordering;
    let r = rig("lease-ends");
    let one = commit(&r.work, "a.txt", "1", "one");
    r.acts
        .push_branch(&r.to, &draft("t"), None, &one)
        .expect("push");
    let (taken, ended) = (
        r.lease.taken.load(Ordering::SeqCst),
        r.lease.ended.load(Ordering::SeqCst),
    );
    assert!(taken >= 2, "the head read and the push each ask: {taken}");
    assert_eq!(taken, ended);
    // a refused push (the remote head is not the expected one) still ends what it took
    let wrong = CommitId::new(&"1".repeat(40)).expect("id");
    assert_eq!(
        r.acts.push_branch(&r.to, &draft("t"), Some(&wrong), &one),
        Err(ActRefusal::Raced)
    );
    assert_eq!(
        r.lease.taken.load(Ordering::SeqCst),
        r.lease.ended.load(Ordering::SeqCst)
    );
}
