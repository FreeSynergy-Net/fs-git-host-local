//! Rows of `log` on gix that pin the command's answers: a two-line subject reads as `git log %s` does, and a commit with a broken time
//! field makes the whole log `Oversize` (never a time of 0).
//!
//! Intended mutants: `summary()` replaced by the first line only (`a_two_line_subject_is_joined_as_git_does`); `seconds()` read without
//! a check (`a_broken_time_field_makes_the_log_oversize`).

mod support;

use std::io::Write;
use std::process::{Command, Stdio};

use fs_module_git::{CommitId, CommitRange, GitRead, GitRefusal, Limit};
use support::{commit, fresh, git, repo};

fn limit() -> Limit {
    Limit::new(10).expect("limit")
}

#[test]
fn a_two_line_subject_is_joined_as_git_does() {
    let dir = fresh("subject");
    git(
        &dir,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "first line\nsecond line\n\nbody",
        ],
    );
    let tip = CommitId::new(&git(&dir, &["rev-parse", "HEAD"])).expect("id");
    let facts = repo(&dir)
        .log(&CommitRange::new(None, tip), limit())
        .expect("log");
    let wanted = git(&dir, &["log", "-1", "--format=%s"]);
    assert_eq!(facts[0].subject.as_str(), wanted);
    assert_eq!(wanted, "first line second line");
}

#[test]
fn a_broken_time_field_makes_the_log_oversize() {
    let dir = fresh("broken-time");
    let root = commit(&dir, "a.txt", "1", "first");
    let tree = git(&dir, &["rev-parse", "HEAD^{tree}"]);
    let body = format!(
        "tree {tree}\nparent {root}\nauthor A <a@example.org> notatime +0000\ncommitter A <a@example.org> 1 +0000\n\nbroken\n"
    );
    let mut child = Command::new("git")
        .current_dir(&dir)
        .args([
            "hash-object",
            "-t",
            "commit",
            "-w",
            "--stdin",
            "--literally",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("git runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(body.as_bytes())
        .expect("write");
    let out = child.wait_with_output().expect("wait");
    let tip = CommitId::new(String::from_utf8(out.stdout).expect("utf8").trim()).expect("id");
    assert_eq!(
        repo(&dir).log(&CommitRange::new(None, tip), limit()),
        Err(GitRefusal::Oversize)
    );
}

#[test]
fn the_range_equals_git_rev_list_on_a_merge_history_with_skewed_dates() {
    let dir = fresh("parity");
    let root = commit(&dir, "a.txt", "1", "root");
    git(&dir, &["checkout", "-q", "-b", "side"]);
    // Dates run backwards on purpose: the walk's own order must not decide which commits belong to the range.
    let dated = |n: &str, date: &str| {
        std::fs::write(dir.join("s.txt"), n).expect("write");
        git(&dir, &["add", "--all"]);
        git(&dir, &["commit", "-q", "--date", date, "-m", n]);
    };
    dated("side-1", "2020-01-03T00:00:00Z");
    dated("side-2", "2020-01-02T00:00:00Z");
    let base = CommitId::new(&git(&dir, &["rev-parse", "HEAD"])).expect("id");
    git(&dir, &["checkout", "-q", "main"]);
    commit(&dir, "m.txt", "m", "main-1");
    git(&dir, &["merge", "-q", "--no-ff", "-m", "merge", "side"]);
    commit(&dir, "m.txt", "m2", "main-2");
    // The head is a branch off the root: the base (a side branch commit, merged into main) is NOT its ancestor; both directions are read.
    git(&dir, &["checkout", "-q", "-b", "other", &root.to_string()]);
    commit(&dir, "o.txt", "o", "other-1");
    let head = CommitId::new(&git(&dir, &["rev-parse", "HEAD"])).expect("id");
    for (b, h) in [
        (Some(base.clone()), head.clone()),
        (Some(head.clone()), base.clone()),
    ] {
        let spec = format!("{}..{}", b.as_ref().expect("base"), h);
        let mut wanted: Vec<String> = git(&dir, &["rev-list", &spec])
            .lines()
            .map(str::to_owned)
            .collect();
        let mut got: Vec<String> = repo(&dir)
            .log(&CommitRange::new(b, h), limit())
            .expect("log")
            .iter()
            .map(|f| f.id.to_string())
            .collect();
        wanted.sort();
        got.sort();
        assert_eq!(got, wanted, "{spec}");
    }
}

#[test]
fn one_commit_over_the_limit_is_too_many() {
    let dir = fresh("toomany");
    commit(&dir, "a.txt", "1", "one");
    commit(&dir, "a.txt", "2", "two");
    let tip = commit(&dir, "a.txt", "3", "three");
    let two = Limit::new(2).expect("limit");
    assert_eq!(
        repo(&dir).log(&CommitRange::new(None, tip.clone()), two),
        Err(GitRefusal::TooMany { limit: 2 })
    );
    let three = Limit::new(3).expect("limit");
    assert_eq!(
        repo(&dir)
            .log(&CommitRange::new(None, tip), three)
            .expect("log")
            .len(),
        3
    );
}
