//! A planted replace ref, a planted commit-graph file and a shallow file must change no answer of `ancestor` and `resolve` (gix rows;
//! replace objects and the commit-graph are off whatever the config says, a shallow repository is refused).
//!
//! Intended mutant: replace refs switched on in `native::open` (`a_planted_replace_ref_changes_neither_ancestor_nor_resolve`).

mod support;

use std::fs;

use fs_module_git::{GitRead, GitRefusal, RefName};
use support::{commit, fresh, git, repo};

#[test]
fn a_planted_replace_ref_changes_neither_ancestor_nor_resolve() {
    let dir = fresh("replace");
    let first = commit(&dir, "a.txt", "1", "first");
    let second = commit(&dir, "a.txt", "2", "second");
    // The tip loses its parent in the replacement: with replace objects on, `first` would no longer be an ancestor of `second`.
    git(&dir, &["replace", "--graft", second.as_str()]);
    let answer = repo(&dir).ancestor(&first, &second).expect("ancestor");
    assert!(answer.is_ancestor, "a replace ref cut the history");
    assert_eq!(answer.merge_base, Some(first));
    assert_eq!(
        repo(&dir).resolve(&RefName::branch("main").expect("ref")),
        Ok(second)
    );
}

#[test]
fn a_planted_commit_graph_file_is_not_read() {
    let dir = fresh("graph");
    let first = commit(&dir, "a.txt", "1", "first");
    let second = commit(&dir, "a.txt", "2", "second");
    git(&dir, &["commit-graph", "write", "--reachable"]);
    let graph = dir.join(".git/objects/info/commit-graph");
    assert!(graph.exists(), "the fixture wrote no graph");
    // Damaged on purpose: a graph that is read at all would be refused or would lie; the answer must come from the objects.
    fs::remove_file(&graph).expect("git writes the graph read-only");
    fs::write(&graph, b"CGPH not a graph").expect("plant");
    let answer = repo(&dir).ancestor(&first, &second).expect("ancestor");
    assert!(answer.is_ancestor);
    assert_eq!(answer.merge_base, Some(first));
}

#[test]
fn a_shallow_repository_is_refused() {
    let dir = fresh("shallow");
    let first = commit(&dir, "a.txt", "1", "first");
    let second = commit(&dir, "a.txt", "2", "second");
    fs::write(dir.join(".git/shallow"), format!("{second}\n")).expect("plant");
    assert_eq!(
        repo(&dir).ancestor(&first, &second),
        Err(GitRefusal::NotARepository)
    );
}

#[test]
fn a_valid_commit_graph_is_off_and_the_answer_comes_from_the_objects() {
    let dir = fresh("graph-valid");
    let first = commit(&dir, "a.txt", "1", "first");
    let second = commit(&dir, "a.txt", "2", "second");
    git(&dir, &["commit-graph", "write", "--reachable"]);
    assert!(dir.join(".git/objects/info/commit-graph").exists());
    // The repository's own config asks for the graph; `open` must still hold it off, else it refuses (fail closed): the answer proves it.
    git(&dir, &["config", "core.commitGraph", "true"]);
    let answer = repo(&dir).ancestor(&first, &second).expect("ancestor");
    assert_eq!(answer.merge_base, Some(first));
}
