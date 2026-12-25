//! The hostile cases of the local kind against REAL repositories (a hostile author name, a planted mailmap, a planted signature setting, a
//! folder inside another repository, a git link). The helpers are `support/mod.rs`.
//!
//! Intended mutants: the oversize limit turned into a cut (`a_hostile_author_name_makes_the_log_oversize_not_cut`); the mailmap switched on
//! (`a_planted_mailmap_does_not_rewrite_the_identity`); a gpg program allowed to run (`a_planted_show_signature_and_gpg_program_run_nothing`).

mod support;

use std::fs;
use std::process::Command;

use fs_module_git::{CommitId, CommitRange, GitRead, GitRefusal, Limit, RefName};
use support::{base, commit, fresh, git, repo};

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
