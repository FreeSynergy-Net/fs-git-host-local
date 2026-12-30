//! The git command for an ACT: the sanitized environment of `command.rs` plus the one thing an act needs, the network over https, with
//! the credential reaching git only through ONE fixed helper program of ours and the token only in the child's environment variable
//! `FS_GIT_TICKET` (never in an argument, a file or a config). Every run has a time limit and a byte bound.
//!
//! Pattern: Facade (one function in front of the process) over values (`Helper`, `Token`).

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use fs_module_git::ActRefusal;

use crate::command::GitBinary;

/// The most bytes one act answer may have.
const MAX_ACT_OUTPUT: u64 = 1024 * 1024;
/// The longest token.
const MAX_TOKEN_BYTES: usize = 256;

/// The one credential helper program: an absolute path of plain characters to a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Helper(PathBuf);

impl Helper {
    /// The path comes from reviewed data only (a program of ours, checked like the git binary once that check exists).
    ///
    /// # Errors
    /// [`ActRefusal::Failed`] when the path is not absolute, not an existing file, or holds a character other than letters, digits,
    /// `/`, `-`, `_`, `.` (git would hand the text to a shell).
    pub fn at(path: PathBuf) -> Result<Self, ActRefusal> {
        let plain = path.to_str().is_some_and(|text| {
            text.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
        });
        if path.is_absolute() && plain && path.is_file() {
            Ok(Self(path))
        } else {
            Err(ActRefusal::Failed)
        }
    }
}

/// A ticket from a lease: letters, digits, `_` and `-` only, at most 256 bytes; its `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Ticket(String);

impl Ticket {
    /// # Errors
    /// [`ActRefusal::Failed`] for an empty, long or odd token.
    pub fn new(text: &str) -> Result<Self, ActRefusal> {
        let plain = text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
        if text.is_empty() || text.len() > MAX_TOKEN_BYTES || !plain {
            return Err(ActRefusal::Failed);
        }
        Ok(Self(text.to_owned()))
    }
}

impl fmt::Debug for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ticket(..)")
    }
}

/// What an act run gave.
pub(crate) struct ActRan {
    pub(crate) stdout: String,
    pub(crate) success: bool,
}

/// The network a run may use.
pub(crate) struct Net<'a> {
    pub(crate) helper: &'a Helper,
    pub(crate) ticket: &'a Ticket,
    /// Only for the rows: a plain folder as the remote (`file` protocol).
    pub(crate) allow_file: bool,
    /// The organisations whose repositories get the token (not a secret): the helper checks the repository path against them.
    pub(crate) organisations: String,
}

/// The command `git <fixed options> -C repo <args>` with the sanitized environment. `identity` is the committer of a tag. `net` is `None`
/// for a local run.
fn sanitized(
    git: &GitBinary,
    repo: &Path,
    args: &[&str],
    identity: Option<(&str, &str)>,
    net: Option<&Net<'_>>,
    extra_env: &[(&str, &Path)],
) -> Command {
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut command = Command::new(git.path());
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
    if let Some(dir) = git.path().parent() {
        command.env("PATH", dir);
    }
    for (key, value) in extra_env {
        command.env(key, value);
    }
    if let Some((name, email)) = identity {
        command
            .env("GIT_COMMITTER_NAME", name)
            .env("GIT_COMMITTER_EMAIL", email)
            .env("GIT_AUTHOR_NAME", name)
            .env("GIT_AUTHOR_EMAIL", email);
    }
    command
        .args(["--no-pager", "--no-replace-objects", "--no-optional-locks"])
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", &format!("core.hooksPath={null}")])
        .args(["-c", "core.pager=cat", "-c", "core.sshCommand=false"])
        .args(["-c", "core.askPass=", "-c", "tag.gpgSign=false"])
        .args(["-c", "commit.gpgSign=false", "-c", "gc.auto=0"])
        .args(["-c", "gpg.program=false", "-c", "gpg.ssh.program=false"])
        .args([
            "-c",
            "http.sslVerify=true",
            "-c",
            "http.followRedirects=false",
        ])
        .args([
            "-c",
            "push.recurseSubmodules=no",
            "-c",
            "push.followTags=false",
        ])
        .args(["-c", "credential.helper="]);
    match net {
        None => {
            command.args(["-c", "protocol.allow=never"]);
        }
        Some(net) => {
            command
                .env(
                    "GIT_ALLOW_PROTOCOL",
                    if net.allow_file {
                        "https:file"
                    } else {
                        "https"
                    },
                )
                .env("FS_GIT_TICKET", &net.ticket.0)
                .env("FS_GIT_ORGANISATIONS", &net.organisations)
                .args([
                    "-c",
                    "protocol.allow=never",
                    "-c",
                    "credential.useHttpPath=true",
                    "-c",
                    "protocol.https.allow=always",
                ])
                .args([
                    "-c",
                    &format!("credential.helper={}", net.helper.0.display()),
                ]);
            if net.allow_file {
                command.args(["-c", "protocol.file.allow=always"]);
            }
        }
    }
    command
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// Run `git <fixed options> -C repo <args>` within `seconds`; the answer is bounded.
pub(crate) fn run_act(
    git: &GitBinary,
    repo: &Path,
    args: &[&str],
    identity: Option<(&str, &str)>,
    net: Option<&Net<'_>>,
    seconds: u64,
) -> Result<ActRan, ActRefusal> {
    run_act_env(git, repo, args, identity, net, seconds, &[])
}

/// The same with more environment variables for the child (a scratch index file: `GIT_INDEX_FILE`); the keys are the caller's fixed words.
pub(crate) fn run_act_env(
    git: &GitBinary,
    repo: &Path,
    args: &[&str],
    identity: Option<(&str, &str)>,
    net: Option<&Net<'_>>,
    seconds: u64,
    extra_env: &[(&str, &Path)],
) -> Result<ActRan, ActRefusal> {
    let mut command = sanitized(git, repo, args, identity, net, extra_env);
    let mut child = command.spawn().map_err(|_| ActRefusal::Failed)?;
    // From here the process exists and may reach the remote: an end we cannot read is `Unconfirmed`, never a clean `Failed`.
    let Some(pipe) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(ActRefusal::Unconfirmed);
    };
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = pipe.take(MAX_ACT_OUTPUT + 1).read_to_end(&mut bytes);
        (read.is_ok() && bytes.len() as u64 <= MAX_ACT_OUTPUT).then_some(bytes)
    });
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(ActRefusal::TimedOut);
            }
            Err(_) => {
                // the state of the process is unknown: stop it, and say that the act may have run
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(ActRefusal::Unconfirmed);
            }
        }
    };
    // The process has ended. An answer we cannot read (over the bound, not UTF-8, a lost reader) is a run that did not succeed with NO
    // report: a push then ends as `Unconfirmed`, never as a clean refusal.
    let unread = ActRan {
        stdout: String::new(),
        success: false,
    };
    let Some(bytes) = reader.join().ok().flatten() else {
        return Ok(unread);
    };
    Ok(String::from_utf8(bytes).map_or(unread, |stdout| ActRan {
        stdout,
        success: status.success(),
    }))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn the_network_child_gets_a_ticket_and_no_secret_variable() {
        let git = GitBinary::discover(&std::env::var_os("PATH").expect("PATH")).expect("git");
        // any plain absolute file does as the helper program here: the command is only built, never run
        let helper = Helper::at(git.path().to_path_buf()).expect("a plain absolute file");
        let ticket = Ticket::new("ticket_abc-1").expect("ticket");
        let net = Net {
            helper: &helper,
            ticket: &ticket,
            allow_file: false,
            organisations: "FreeSynergy-Net".to_owned(),
        };
        let command = sanitized(&git, Path::new("."), &["ls-remote"], None, Some(&net), &[]);
        let envs: Vec<(String, Option<String>)> = command
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();
        assert!(
            envs.iter()
                .any(|(k, v)| k == "FS_GIT_TICKET" && v.as_deref() == Some("ticket_abc-1"))
        );
        assert!(
            !envs
                .iter()
                .any(|(k, _)| k.contains("LEASE") || k.contains("TOKEN"))
        );
        let args: Vec<&OsStr> = command.get_args().collect();
        assert!(
            !args
                .iter()
                .any(|a| a.to_string_lossy().contains("ticket_abc-1"))
        );
    }
}
