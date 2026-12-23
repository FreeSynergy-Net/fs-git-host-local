//! The local kind against REAL repositories (built with the git command in a temp folder under the target dir, never /tmp).
//!
//! Intended mutants: `-M` dropped from the diff (`a_rename_reports_both_sides`); `--no-textconv`/`core.fsmonitor=false`/`core.hooksPath`
//! dropped (`a_planted_config_does_nothing`); the `.git` file check dropped (`a_gitdir_file_is_refused`); the limit check turned into a
//! truncate (`the_kit_passes_on_a_real_repository`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fs_git_host_local::{GitBinary, LocalRepository};
use fs_kernel_git::kit::{Fixture, run_git_read_conformance};
use fs_kernel_git::{Change, CommitId, CommitRange, GitRead, GitRefusal, Limit, RefName, RepoPath};

fn base() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("local-kind")
}

fn git_binary() -> GitBinary {
    GitBinary::discover(&std::env::var_os("PATH").expect("PATH"))
        .expect("a git binary on this machine")
}

/// Run the plain git command for test setup only (this is the test's own environment, not the kind's).
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=FreeSynergy",
            "-c",
            "user.email=support@freesynergy.net",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .expect("utf8")
        .trim()
        .to_owned()
}

fn commit(dir: &Path, file: &str, text: &str, message: &str) -> CommitId {
    fs::write(dir.join(file), text).expect("write");
    git(dir, &["add", "--all"]);
    git(dir, &["commit", "-q", "-m", message]);
    CommitId::new(&git(dir, &["rev-parse", "HEAD"])).expect("id")
}

fn fresh(name: &str) -> PathBuf {
    let dir = base().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    git(&dir, &["init", "-q", "-b", "main"]);
    dir
}

fn repo(dir: &Path) -> LocalRepository {
    LocalRepository::new(RepoPath::new(dir).expect("absolute path"), git_binary())
}

#[test]
fn the_kit_passes_on_a_real_repository() {
    let dir = fresh("kit");
    let root = commit(&dir, "a.txt", "1", "first");
    let middle = commit(&dir, "b.txt", "2", "second");
    let tip = commit(&dir, "a.txt", "3", "third");
    let fixture = Fixture {
        root,
        middle,
        tip,
        unknown: CommitId::new(&"9".repeat(40)).expect("id"),
        other_hash: CommitId::new(&"ab".repeat(32)).expect("id"),
    };
    assert_eq!(run_git_read_conformance(&repo(&dir), &fixture), Ok(()));
}

#[test]
fn resolve_and_changed_paths_on_a_real_repository() {
    let dir = fresh("paths");
    let one = commit(
        &dir,
        "old.txt",
        "same content\nmore lines of it\neven more\n",
        "one",
    );
    git(&dir, &["mv", "old.txt", "new.txt"]);
    git(&dir, &["commit", "-q", "-m", "rename"]);
    let two = CommitId::new(&git(&dir, &["rev-parse", "HEAD"])).expect("id");
    let r = repo(&dir);
    assert_eq!(
        r.resolve(&RefName::branch("main").expect("ref")),
        Ok(two.clone())
    );
    assert_eq!(
        r.resolve(&RefName::branch("nope").expect("ref")),
        Err(GitRefusal::UnknownRef)
    );
    let got = r
        .changed_paths(
            &CommitRange::new(Some(one), two),
            Limit::new(10).expect("limit"),
        )
        .expect("diff");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path.as_bytes(), b"new.txt");
    assert!(
        matches!(&got[0].change, Change::Renamed { from } if from.as_bytes() == b"old.txt"),
        "a rename reports both sides"
    );
}

#[test]
fn a_planted_config_does_nothing() {
    let dir = fresh("planted");
    let marker = base().join("planted-marker");
    let _ = fs::remove_file(&marker);
    let script = base().join("planted.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch {}\nexit 1\n", marker.display()),
    )
    .expect("script");
    git(
        &dir,
        &["config", "core.fsmonitor", &script.display().to_string()],
    );
    git(
        &dir,
        &["config", "diff.external", &script.display().to_string()],
    );
    git(
        &dir,
        &["config", "core.pager", &script.display().to_string()],
    );
    git(
        &dir,
        &["config", "core.sshCommand", &script.display().to_string()],
    );
    git(
        &dir,
        &[
            "config",
            "diff.evil.textconv",
            &script.display().to_string(),
        ],
    );
    fs::write(dir.join(".gitattributes"), "*.txt diff=evil\n").expect("attributes");
    fs::create_dir_all(dir.join(".git/hooks")).expect("hooks dir");
    for hook in [
        "post-checkout",
        "reference-transaction",
        "post-index-change",
    ] {
        let path = dir.join(".git/hooks").join(hook);
        fs::write(&path, format!("#!/bin/sh\ntouch {}\n", marker.display())).expect("hook");
        let _ = Command::new("chmod").arg("+x").arg(&path).status();
    }
    let a = commit(&dir, "a.txt", "1", "first");
    let b = commit(&dir, "a.txt", "2", "second");
    let _ = fs::remove_file(&marker);
    let r = repo(&dir);
    let limit = Limit::new(10).expect("limit");
    let range = CommitRange::new(Some(a.clone()), b.clone());
    r.ancestor(&a, &b).expect("ancestor");
    r.log(&range, limit).expect("log");
    r.changed_paths(&range, limit).expect("diff");
    r.resolve(&RefName::branch("main").expect("ref"))
        .expect("resolve");
    assert!(!marker.exists(), "a command of the planted config ran");
}

#[test]
fn a_gitdir_file_is_refused() {
    let dir = fresh("gitdirfile");
    let a = commit(&dir, "a.txt", "1", "first");
    let outside = fresh("gitdirfile-outside");
    let elsewhere = base().join("gitdirfile-link");
    let _ = fs::remove_dir_all(&elsewhere);
    fs::create_dir_all(&elsewhere).expect("mkdir");
    fs::write(
        elsewhere.join(".git"),
        format!("gitdir: {}\n", outside.join(".git").display()),
    )
    .expect("gitdir file");
    assert_eq!(
        repo(&elsewhere).resolve(&RefName::branch("main").expect("ref")),
        Err(GitRefusal::NotARepository)
    );
    assert_eq!(
        repo(&elsewhere).ancestor(&a, &a),
        Err(GitRefusal::NotARepository)
    );
}

#[test]
fn not_a_repository_and_no_git_are_refused() {
    let dir = base().join("empty-dir");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    let id = CommitId::new(&"1".repeat(40)).expect("id");
    assert_eq!(
        repo(&dir).ancestor(&id, &id),
        Err(GitRefusal::NotARepository)
    );
    assert_eq!(
        GitBinary::discover(std::ffi::OsStr::new("")),
        Err(GitRefusal::NoGitBinary)
    );
}

#[test]
fn a_hostile_author_name_makes_the_log_oversize_not_cut() {
    let dir = fresh("hostile");
    commit(&dir, "a.txt", "1", "first");
    git(
        &dir,
        &[
            "-c",
            "user.name=Evil\u{202e}Name",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "hostile",
        ],
    );
    let tip = CommitId::new(&git(&dir, &["rev-parse", "HEAD"])).expect("id");
    let got = repo(&dir).log(&CommitRange::new(None, tip), Limit::new(10).expect("limit"));
    assert_eq!(got, Err(GitRefusal::Oversize));
}

/// Honest note: the log format reads `%an`/`%ae` (the raw author), which a mailmap never rewrites, so this row passes even without the
/// defensive flags (`--no-mailmap`, `log.mailmap=false`, `mailmap.file=`); it pins the RESULT (raw identity) so a later change to `%aN` fails.
#[test]
fn a_planted_mailmap_does_not_rewrite_the_identity() {
    let dir = fresh("mailmap");
    fs::write(
        dir.join(".mailmap"),
        "Somebody Else <else@example.org> <support@freesynergy.net>\n",
    )
    .expect("mailmap");
    git(
        &dir,
        &[
            "config",
            "mailmap.file",
            &dir.join(".mailmap").display().to_string(),
        ],
    );
    let tip = commit(&dir, "a.txt", "1", "first");
    let log = repo(&dir)
        .log(&CommitRange::new(None, tip), Limit::new(10).expect("limit"))
        .expect("log");
    assert_eq!(log[0].author.email(), "support@freesynergy.net");
    assert_eq!(log[0].author.name(), "FreeSynergy");
}

#[test]
fn a_planted_show_signature_and_gpg_program_run_nothing() {
    let dir = fresh("gpg");
    let marker = base().join("gpg-marker");
    let script = base().join("gpg.sh");
    fs::write(
        &script,
        format!("#!/bin/sh\ntouch {}\nexit 1\n", marker.display()),
    )
    .expect("script");
    let _ = Command::new("chmod").arg("+x").arg(&script).status();
    for key in ["gpg.program", "gpg.ssh.program", "gpg.x509.program"] {
        git(&dir, &["config", key, &script.display().to_string()]);
    }
    git(&dir, &["config", "log.showSignature", "true"]);
    let tip = commit(&dir, "a.txt", "1", "first");
    let _ = fs::remove_file(&marker);
    repo(&dir)
        .log(&CommitRange::new(None, tip), Limit::new(10).expect("limit"))
        .expect("log");
    assert!(
        !marker.exists(),
        "the gpg program of the repository config ran"
    );
}

#[test]
fn a_folder_inside_another_repository_is_not_read_as_the_parent() {
    let parent = fresh("nested");
    let id = commit(&parent, "a.txt", "1", "first");
    let inner = parent.join("plain-folder");
    fs::create_dir_all(&inner).expect("mkdir");
    assert_eq!(
        repo(&inner).resolve(&RefName::branch("main").expect("ref")),
        Err(GitRefusal::NotARepository)
    );
    assert_eq!(
        repo(&inner).ancestor(&id, &id),
        Err(GitRefusal::NotARepository)
    );
}

#[cfg(unix)]
#[test]
fn a_git_link_is_refused_like_a_git_file() {
    let real = fresh("linked-real");
    let id = commit(&real, "a.txt", "1", "first");
    let holder = base().join("linked-holder");
    let _ = fs::remove_dir_all(&holder);
    fs::create_dir_all(&holder).expect("mkdir");
    std::os::unix::fs::symlink(real.join(".git"), holder.join(".git")).expect("symlink");
    assert_eq!(
        repo(&holder).ancestor(&id, &id),
        Err(GitRefusal::NotARepository)
    );
}
