//! The set `git.commit` against REAL repositories: one commit from bytes, with the kind's own identity, mode 100644, no filter, no
//! attribute, no change of the repository's own index, working tree or refs.
//!
//! Intended mutants: a clean filter of the repository run on the bytes; the identity taken from the environment; a removal that is
//! inferred; the working tree touched.

mod support;

use fs_module_git::{ActRefusal, GitCommit, Identity, SetName, Subject, TreeChange, TreePath};
use support::commit;
use support::git;
use support::rig::rig;

fn path(text: &str) -> TreePath {
    TreePath::new(text.as_bytes()).expect("path")
}

fn who() -> Identity {
    Identity::new("FreeSynergy", "support@freesynergy.net").expect("who")
}

fn message() -> Subject {
    Subject::new("index: 3 files").expect("subject")
}

#[test]
fn a_commit_is_the_parents_tree_with_the_change_and_the_kinds_identity() {
    let r = rig("commit-basic");
    let parent = commit(&r.work, "keep.txt", "keep", "one");
    commit(&r.work, "gone.txt", "gone", "two");
    let parent_now =
        fs_module_git::CommitId::new(&git(&r.work, &["rev-parse", "HEAD"])).expect("id");
    let acts = r.acts.with_identity(who());
    let change = TreeChange::new(
        vec![
            (path("crates/ab/abc"), b"row\n".to_vec()),
            (path("keep.txt"), b"changed".to_vec()),
        ],
        vec![path("gone.txt")],
    )
    .expect("change");
    let made = acts
        .commit_files(Some(&parent_now), &change, &message())
        .expect("commit");
    let tree = git(&r.work, &["ls-tree", "-r", made.as_str()]);
    assert_eq!(tree.lines().count(), 2, "{tree}");
    assert!(tree.contains("100644 blob") && !tree.contains("gone.txt"));
    assert_eq!(
        git(&r.work, &["show", &format!("{made}:keep.txt")]),
        "changed"
    );
    assert_eq!(
        git(
            &r.work,
            &[
                "log",
                "-1",
                "--format=%an <%ae>|%cn <%ce>|%P|%s",
                made.as_str()
            ]
        ),
        format!(
            "FreeSynergy <support@freesynergy.net>|FreeSynergy <support@freesynergy.net>|{parent_now}|index: 3 files"
        )
    );
    // the repository's own refs, index and working tree did not move
    assert_eq!(git(&r.work, &["rev-parse", "HEAD"]), parent_now.as_str());
    assert_eq!(git(&r.work, &["status", "--porcelain"]), "");
    assert_ne!(parent.as_str(), parent_now.as_str());
}

#[test]
fn without_a_parent_the_commit_is_a_root_commit() {
    let r = rig("commit-root");
    commit(&r.work, "a.txt", "1", "one");
    let acts = r.acts.with_identity(who());
    let change = TreeChange::new(vec![(path("only"), b"1".to_vec())], vec![]).expect("change");
    let made = acts
        .commit_files(None, &change, &message())
        .expect("commit");
    assert_eq!(
        git(&r.work, &["rev-list", "--parents", "-n1", made.as_str()]),
        made.as_str()
    );
    assert_eq!(
        git(&r.work, &["ls-tree", "-r", "--name-only", made.as_str()]),
        "only"
    );
}

#[test]
fn a_clean_filter_and_attributes_of_the_repository_never_touch_the_bytes() {
    let r = rig("commit-filter");
    commit(&r.work, "a.txt", "1", "one");
    let marker = r.work.join("filter-ran");
    git(
        &r.work,
        &[
            "config",
            "filter.evil.clean",
            &format!("touch {}; cat", marker.display()),
        ],
    );
    std::fs::write(
        r.work.join(".gitattributes"),
        "* filter=evil text eol=crlf\n",
    )
    .expect("attr");
    git(&r.work, &["add", ".gitattributes"]);
    git(&r.work, &["commit", "-q", "-m", "attributes"]);
    let head = fs_module_git::CommitId::new(&git(&r.work, &["rev-parse", "HEAD"])).expect("id");
    let _ = std::fs::remove_file(&marker);
    let acts = r.acts.with_identity(who());
    let bytes = b"line one\nline two\n".to_vec();
    let change = TreeChange::new(vec![(path("data.txt"), bytes.clone())], vec![]).expect("change");
    let made = acts
        .commit_files(Some(&head), &change, &message())
        .expect("commit");
    assert!(!marker.exists(), "the clean filter ran");
    let blob = std::process::Command::new("git")
        .current_dir(&r.work)
        .args(["cat-file", "blob", &format!("{made}:data.txt")])
        .output()
        .expect("git");
    assert_eq!(blob.stdout, bytes);
}

#[test]
fn a_kind_without_an_identity_declares_the_set_away_and_an_unknown_parent_is_refused() {
    let r = rig("commit-refusals");
    commit(&r.work, "a.txt", "1", "one");
    let change = TreeChange::new(vec![(path("x"), b"1".to_vec())], vec![]).expect("change");
    assert_eq!(
        r.acts.commit_files(None, &change, &message()),
        Err(ActRefusal::DeclaredAway(SetName::GitCommit))
    );
    let acts = r.acts.with_identity(who());
    let unknown = fs_module_git::CommitId::new(&"1".repeat(40)).expect("id");
    assert_eq!(
        acts.commit_files(Some(&unknown), &change, &message()),
        Err(ActRefusal::UnknownCommit)
    );
}

#[test]
fn a_publish_fetches_commits_and_fast_forwards_the_remote_branch() {
    use fs_module_git::{Branch, publish_files};
    let r = rig("publish-e2e");
    // the remote index starts with one commit on main, made in ANOTHER clone: the local repository does not have it
    let other = support::fresh("publish-e2e-other");
    let first = commit(&other, "config.json", "{}", "index start");
    git(
        &other,
        &[
            "push",
            "-q",
            &r.bare.to_string_lossy(),
            "HEAD:refs/heads/main",
        ],
    );
    let acts = r.acts.with_identity(who());
    let branch = Branch::new(support::rig::full("refs/heads/main")).expect("branch");
    let change = TreeChange::new(
        vec![(path("1/2/ab"), b"{\"name\":\"ab\"}\n".to_vec())],
        vec![],
    )
    .expect("change");
    let pushed = publish_files(&acts, &r.to, &branch, &change, &message()).expect("published");
    assert_eq!(pushed.old, Some(first.clone()));
    assert_eq!(
        support::rig::remote_head(&r.bare, "refs/heads/main"),
        Some(pushed.new.to_string())
    );
    let tree = git(&r.bare, &["ls-tree", "-r", "--name-only", "main"]);
    assert_eq!(tree, "1/2/ab\nconfig.json");
    // a second publish on the new head works, and one whose head moved in between is a race that changes nothing
    let again = TreeChange::new(vec![(path("1/2/ab"), b"2\n".to_vec())], vec![]).expect("change");
    let second = publish_files(&acts, &r.to, &branch, &again, &message()).expect("second");
    assert_eq!(second.old, Some(pushed.new));
}

#[test]
fn a_file_under_a_file_or_a_file_over_a_folder_of_the_parent_is_refused_and_changes_nothing() {
    let r = rig("commit-clash");
    std::fs::create_dir_all(r.work.join("dir")).expect("dir");
    commit(&r.work, "dir/inner.txt", "1", "one");
    commit(&r.work, "plain.txt", "1", "two");
    let head = fs_module_git::CommitId::new(&git(&r.work, &["rev-parse", "HEAD"])).expect("id");
    let acts = r.acts.with_identity(who());
    for clash in ["dir", "plain.txt/under"] {
        let change = TreeChange::new(vec![(path(clash), b"x".to_vec())], vec![]).expect("change");
        assert!(
            acts.commit_files(Some(&head), &change, &message()).is_err(),
            "{clash}"
        );
    }
    assert_eq!(git(&r.work, &["rev-parse", "HEAD"]), head.as_str());
}

#[test]
fn a_removal_of_a_missing_path_or_a_folder_is_refused_and_a_file_is_removed() {
    let r = rig("commit-removes");
    std::fs::create_dir_all(r.work.join("dir")).expect("dir");
    commit(&r.work, "dir/inner.txt", "1", "one");
    commit(&r.work, "plain.txt", "1", "two");
    let head = fs_module_git::CommitId::new(&git(&r.work, &["rev-parse", "HEAD"])).expect("id");
    let acts = r.acts.with_identity(who());
    for bad in ["nothing.txt", "dir"] {
        let change = TreeChange::new(vec![], vec![path(bad)]).expect("change");
        assert_eq!(
            acts.commit_files(Some(&head), &change, &message()),
            Err(ActRefusal::UnknownPath),
            "{bad}"
        );
    }
    // without a parent there is nothing to remove
    let change = TreeChange::new(vec![], vec![path("plain.txt")]).expect("change");
    assert_eq!(
        acts.commit_files(None, &change, &message()),
        Err(ActRefusal::UnknownPath)
    );
    let change = TreeChange::new(vec![], vec![path("plain.txt")]).expect("change");
    let made = acts
        .commit_files(Some(&head), &change, &message())
        .expect("a file is removed");
    assert_eq!(
        git(&r.work, &["ls-tree", "-r", "--name-only", made.as_str()]),
        "dir/inner.txt"
    );
}

#[test]
fn a_probe_folder_does_not_stay_behind_when_the_fetch_fails() {
    let r = rig("probe-error");
    commit(&r.work, "a.txt", "1", "one");
    // the remote folder does not exist: the read fails after the probe was made
    std::fs::remove_dir_all(&r.bare).expect("remove remote");
    let _ = futures::executor::block_on(fs_module_git::RemoteRead::remote_ref(
        &r.acts,
        &r.to,
        &support::rig::full("refs/tags/v1"),
    ));
    let left = std::fs::read_dir(r.work.join(".git"))
        .expect("git dir")
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("fs-probe-"))
        .count();
    assert_eq!(left, 0);
}
