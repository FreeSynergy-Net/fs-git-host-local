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
