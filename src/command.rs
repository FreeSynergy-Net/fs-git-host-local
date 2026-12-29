//! The git command in a SANITIZED environment: the one place a process starts. Nothing of the machine's or the repository's own settings
//! can make a read run code or reach the network (rule G5): no system or global config, no hooks, no fsmonitor, no pager, no
//! external diff, no textconv, no replace refs, no credential helper, every protocol off, stdin closed, output bounded.
//!
//! Pattern: Facade (one function in front of the process) over a value (`GitBinary`).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use fs_module_git::GitRefusal;

/// The most bytes one git answer may have; a hostile repository cannot make us hold more.
pub(crate) const MAX_OUTPUT: u64 = 64 * 1024 * 1024;

/// The path of the git program, found once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitBinary(PathBuf);

impl GitBinary {
    /// The first `git` in the directories of `path_var` (a PATH-style list).
    ///
    /// # Errors
    /// [`GitRefusal::NoGitBinary`] when there is none.
    pub fn discover(path_var: &std::ffi::OsStr) -> Result<Self, GitRefusal> {
        let names: &[&str] = if cfg!(windows) {
            &["git.exe"]
        } else {
            &["git"]
        };
        for dir in std::env::split_paths(path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_absolute() && candidate.is_file() {
                    return Ok(Self(candidate));
                }
            }
        }
        Err(GitRefusal::NoGitBinary)
    }

    /// This exact program.
    #[must_use]
    pub fn at(path: PathBuf) -> Self {
        Self(path)
    }
}

impl GitBinary {
    /// The program's path (for the act runner of this crate).
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

/// What a run gave.
pub(crate) struct Ran {
    pub(crate) stdout: Vec<u8>,
    pub(crate) success: bool,
    pub(crate) code: Option<i32>,
}

fn null_device() -> &'static str {
    if cfg!(windows) { "NUL" } else { "/dev/null" }
}

/// Run `git <fixed options> -C repo <args>`; `args` are built by this crate from checked values only.
pub(crate) fn run(git: &GitBinary, repo: &Path, args: &[&str]) -> Result<Ran, GitRefusal> {
    let null = null_device();
    let mut command = Command::new(&git.0);
    command
        .env_clear()
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_CONFIG_SYSTEM", null)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_NO_LAZY_FETCH", "1");
    // discovery never walks up out of the folder we were given (rule M2): the ceiling is its parent
    if let Some(parent) = repo.parent() {
        command.env("GIT_CEILING_DIRECTORIES", parent);
    }
    if let Some(dir) = git.0.parent() {
        command.env("PATH", dir);
    }
    command
        .args(["--no-pager", "--no-replace-objects", "--no-optional-locks"])
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", &format!("core.hooksPath={null}")])
        .args(["-c", "core.pager=cat"])
        .args(["-c", "core.sshCommand=false"])
        .args(["-c", "core.askPass="])
        .args(["-c", "credential.helper="])
        .args(["-c", "protocol.allow=never"])
        .args(["-c", "diff.external="])
        .args(["-c", "log.mailmap=false"])
        .args(["-c", "mailmap.file="])
        .args(["-c", "mailmap.blob="])
        .args(["-c", "log.showSignature=false"])
        .args(["-c", "gpg.program=false"])
        .args(["-c", "gpg.ssh.program=false"])
        .args(["-c", "gpg.x509.program=false"])
        .args(["-c", "gc.auto=0"])
        .args(["-c", "maintenance.auto=false"])
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| GitRefusal::Failed)?;
    let mut stdout = Vec::new();
    let read = match child.stdout.take() {
        Some(pipe) => pipe.take(MAX_OUTPUT + 1).read_to_end(&mut stdout),
        None => Ok(0),
    };
    if read.is_err() || stdout.len() as u64 > MAX_OUTPUT {
        let _ = child.kill();
        let _ = child.wait();
        return Err(if read.is_err() {
            GitRefusal::Failed
        } else {
            GitRefusal::Oversize
        });
    }
    let status = child.wait().map_err(|_| GitRefusal::Failed)?;
    Ok(Ran {
        stdout,
        success: status.success(),
        code: status.code(),
    })
}
