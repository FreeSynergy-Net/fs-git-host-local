//! The helpers of the tests against real repositories (a temp folder under the target dir, never /tmp).
//!
//! Pattern: Test fixture (a fresh repository made with the git command).

pub mod rig;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use fs_git_host_local::{GitBinary, LocalRepository};
use fs_module_git::{CommitId, RepoPath};

pub fn base() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("release-chain")
}

pub fn git_binary() -> GitBinary {
    GitBinary::discover(&std::env::var_os("PATH").expect("PATH"))
        .expect("a git binary on this machine")
}

/// Run the plain git command for test setup only (this is the test's own environment, not the kind's).
pub fn git(dir: &Path, args: &[&str]) -> String {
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

pub fn commit(dir: &Path, file: &str, text: &str, message: &str) -> CommitId {
    fs::write(dir.join(file), text).expect("write");
    git(dir, &["add", "--all"]);
    git(dir, &["commit", "-q", "-m", message]);
    CommitId::new(&git(dir, &["rev-parse", "HEAD"])).expect("id")
}

pub fn fresh(name: &str) -> PathBuf {
    let dir = base().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    git(&dir, &["init", "-q", "-b", "main"]);
    dir
}

#[allow(dead_code)]
pub fn repo(dir: &Path) -> LocalRepository {
    LocalRepository::new(RepoPath::new(dir).expect("absolute path"), git_binary())
}
