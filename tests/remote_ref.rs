//! `LocalActs` as a `git.remote` kind against REAL repositories: a bare folder is the remote. The kit rows (branch, lightweight tag,
//! annotated tag, tag of a tag, missing name, prefix of an existing name) and the objects the probe reads for a tag of a tree.
//!
//! Intended mutants: a tag of a tag taken as an annotated tag of a commit; a prefix of a name taken as a match; a tag of a tree taken as
//! a commit.

mod support;

use fs_module_git::kit::{RemoteFixture, run_remote_read_conformance};
use fs_module_git::{Answer, CommitId, RemoteRead, RemoteRef};
use support::commit;
use support::git;
use support::rig::{full, rig};

fn id(text: &str) -> CommitId {
    CommitId::new(text).expect("id")
}

#[test]
fn the_local_kind_passes_the_kit() {
    let r = rig("remote-kit");
    let one = commit(&r.work, "a.txt", "1", "one");
    git(&r.work, &["tag", "light", one.as_str()]);
    git(&r.work, &["tag", "-a", "-m", "release", "v1", one.as_str()]);
    let tag_v1 = git(&r.work, &["rev-parse", "v1"]);
    git(&r.work, &["tag", "-a", "-m", "again", "nested", "v1"]);
    git(
        &r.work,
        &[
            "push",
            "-q",
            &r.bare.to_string_lossy(),
            "HEAD:refs/heads/main",
        ],
    );
    git(
        &r.work,
        &[
            "push",
            "-q",
            &r.bare.to_string_lossy(),
            "refs/tags/light",
            "refs/tags/v1",
            "refs/tags/nested",
        ],
    );
    let fixture = RemoteFixture {
        repo: r.to.clone(),
        branch: (full("refs/heads/main"), one.clone()),
        lightweight: (full("refs/tags/light"), one.clone()),
        annotated: (full("refs/tags/v1"), id(&tag_v1), one),
        nested: full("refs/tags/nested"),
        missing: full("refs/tags/none"),
        prefix_of_existing: full("refs/tags/v"),
    };
    assert_eq!(
        futures::executor::block_on(run_remote_read_conformance(&r.acts, &fixture)),
        Ok(())
    );
}

#[test]
fn a_tag_of_a_tree_exists_and_is_other() {
    let r = rig("remote-tree");
    commit(&r.work, "a.txt", "1", "one");
    let tree = git(&r.work, &["rev-parse", "HEAD^{tree}"]);
    git(&r.work, &["tag", "-a", "-m", "of a tree", "treetag", &tree]);
    git(
        &r.work,
        &["push", "-q", &r.bare.to_string_lossy(), "refs/tags/treetag"],
    );
    let Answer::Facts { value, .. } =
        futures::executor::block_on(r.acts.remote_ref(&r.to, &full("refs/tags/treetag")))
    else {
        panic!("facts")
    };
    assert_eq!(value, Some(RemoteRef::Other));
}

#[test]
fn no_probe_folder_stays_behind() {
    let r = rig("remote-probe");
    let one = commit(&r.work, "a.txt", "1", "one");
    git(&r.work, &["tag", "-a", "-m", "release", "v1", one.as_str()]);
    git(
        &r.work,
        &["push", "-q", &r.bare.to_string_lossy(), "refs/tags/v1"],
    );
    futures::executor::block_on(r.acts.remote_ref(&r.to, &full("refs/tags/v1")));
    let left: Vec<_> = std::fs::read_dir(r.work.join(".git"))
        .expect("git dir")
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("fs-probe-"))
        .collect();
    assert!(left.is_empty(), "the probe folder is removed");
}
