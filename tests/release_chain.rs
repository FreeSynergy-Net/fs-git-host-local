//! The proof run of the new release tool, the GIT half end to end on real bare repositories (no network): the module repository gets
//! its green commit by fast-forward, the tag is free, the annotated tag is made, and the index repository gets ONE commit with the new
//! row; every refusal of the order is a row (Raced, TagExists, NoHead). The words are the ones of `release.proof.yaml`
//! (steps land, tag-free, tag, read-index, change, publish).
//!
//! Pattern: Test fixture (two rigs: the module remote and the test index remote).

mod release_chain_support;

use std::collections::BTreeMap;

use fs_git_service::LocalRepository;
use fs_module_git::RepoPath;
use fs_module_git::{
    ActRefusal, Answer, Branch, GitAct, GitFetch, Identity, PublishRefusal, RemoteRead, RemoteRef,
    Subject, TreeLimits, change_between, publish_files, read_tree_texts,
};
use release_chain_support::commit;
use release_chain_support::git;
use release_chain_support::rig::{full, remote_head, rig, tag_request};

const ROW: &str = "{\"name\":\"fs-object-raster\",\"vers\":\"0.1.1-proof.1\",\"cksum\":\"00\"}\n";
const ROW_PATH: &str = "fs/-o/fs-object-raster";

fn main_branch() -> Branch {
    Branch::new(full("refs/heads/main")).expect("branch")
}

fn limits() -> TreeLimits {
    TreeLimits {
        max_files: 100,
        max_file_bytes: 65_536,
        max_total_bytes: 1_048_576,
    }
}

fn who() -> Identity {
    Identity::new("FreeSynergy", "support@freesynergy.net").expect("who")
}

fn tag_state(r: &release_chain_support::rig::Rig, name: &str) -> Option<RemoteRef> {
    let Answer::Facts { value, .. } = futures::executor::block_on(
        r.acts
            .remote_ref(&r.to, &full(&format!("refs/tags/{name}"))),
    ) else {
        panic!("facts")
    };
    value
}

#[test]
fn land_tag_then_publish_to_the_index_and_every_refusal_of_the_order() {
    // 1. LAND: main of the module is at `one`; the green commit is `two`
    let module = rig("chain-module");
    let one = commit(&module.work, "lib.rs", "1", "one");
    git(
        &module.work,
        &["push", "-q", &module.bare.to_string_lossy(), "main"],
    );
    let two = commit(&module.work, "lib.rs", "2", "two");
    let stale = Branch::new(full("refs/heads/main")).expect("branch");
    // a caller that read main wrongly (not `one`) is raced and nothing changes
    assert_eq!(
        module
            .acts
            .advance_fast_forward(&module.to, &stale, &two, &two),
        Err(ActRefusal::Raced)
    );
    assert_eq!(
        remote_head(&module.bare, "refs/heads/main"),
        Some(one.to_string())
    );
    let landed = module
        .acts
        .advance_fast_forward(&module.to, &main_branch(), &one, &two)
        .expect("land");
    assert_eq!((landed.old, landed.new), (Some(one.clone()), two.clone()));
    // 2. TAG: free, then made, then taken
    assert_eq!(tag_state(&module, "v0.1.1-proof.1"), None);
    module
        .acts
        .tag_annotated(&module.to, &tag_request("v0.1.1-proof.1", &two))
        .expect("tag");
    assert!(matches!(
        tag_state(&module, "v0.1.1-proof.1"),
        Some(RemoteRef::AnnotatedTag { commit, .. }) if commit == two
    ));
    assert_eq!(
        module
            .acts
            .tag_annotated(&module.to, &tag_request("v0.1.1-proof.1", &two)),
        Err(ActRefusal::TagExists)
    );
    // 3. READ THE INDEX, GENERATE, CHANGE, PUBLISH: the index repository holds config.json and an older row
    let index = rig("chain-index");
    commit(&index.work, "config.json", "{\"dl\":\"x\"}\n", "seed");
    commit(&index.work, "readme.md", "test index\n", "readme");
    git(
        &index.work,
        &["push", "-q", &index.bare.to_string_lossy(), "main"],
    );
    let acts = index.acts.with_identity(who());
    let head = acts
        .fetch_head(&index.to, &main_branch())
        .expect("fetch")
        .expect("head");
    let deployed = read_tree_texts(&reader(&index.work), &head, None, &limits()).expect("read");
    assert!(deployed.contains_key("config.json") && !deployed.contains_key(ROW_PATH));
    // the generated set is the crate rows; config.json and readme.md are not in it and stay
    let wanted: BTreeMap<String, String> = BTreeMap::from([(ROW_PATH.to_owned(), ROW.to_owned())]);
    let change = change_between(&wanted, &deployed, &|p| p.starts_with("fs/"))
        .expect("change")
        .expect("something to publish");
    let subject = Subject::new("fs-object-raster 0.1.1-proof.1").expect("subject");
    let pushed =
        publish_files(&acts, &index.to, &main_branch(), &change, &subject).expect("publish");
    assert_eq!(pushed.old, Some(head.clone()));
    assert_eq!(
        remote_head(&index.bare, "refs/heads/main"),
        Some(pushed.new.to_string())
    );
    let row = git(
        &index.bare,
        &["show", &format!("{}:{ROW_PATH}", pushed.new)],
    );
    assert_eq!(format!("{row}\n"), ROW);
    // config.json and the readme stay, ONE commit on top of the old head
    let tree = git(
        &index.bare,
        &["ls-tree", "-r", "--name-only", pushed.new.as_str()],
    );
    assert!(
        tree.contains("config.json") && tree.contains("readme.md"),
        "{tree}"
    );
    assert_eq!(
        git(
            &index.bare,
            &["rev-list", "--count", &format!("{head}..{}", pushed.new)]
        ),
        "1"
    );
    // the same wanted files again: nothing to publish
    let head_now = acts
        .fetch_head(&index.to, &main_branch())
        .expect("fetch")
        .expect("head");
    assert_eq!(head_now, pushed.new);
    let now = read_tree_texts(&reader(&index.work), &head_now, None, &limits()).expect("read");
    assert_eq!(
        change_between(&wanted, &now, &|p| p.starts_with("fs/")).expect("change"),
        None
    );
}

#[test]
fn a_publish_to_a_branch_that_does_not_exist_is_no_head() {
    let index = rig("chain-no-head");
    commit(&index.work, "config.json", "{}\n", "seed");
    let acts = index.acts.with_identity(who());
    let change = change_between(
        &BTreeMap::from([(ROW_PATH.to_owned(), ROW.to_owned())]),
        &BTreeMap::new(),
        &|_| false,
    )
    .expect("change")
    .expect("some");
    let subject = Subject::new("x").expect("subject");
    // the remote is empty: no main there
    assert_eq!(
        publish_files(&acts, &index.to, &main_branch(), &change, &subject),
        Err(PublishRefusal::NoHead)
    );
    assert_eq!(remote_head(&index.bare, "refs/heads/main"), None);
}

fn reader(dir: &std::path::Path) -> LocalRepository {
    LocalRepository::open(&RepoPath::new(dir).expect("absolute path")).expect("open repository")
}
