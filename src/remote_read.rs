//! `LocalActs` as a `git.remote` kind: what the remote says a branch or a tag points at, by `git ls-remote` and, for a tag, a probe fetch into
//! a scratch repository INSIDE the git folder of the registered repository (never the working tree, never `/tmp`), so the type of the objects is
//! READ, not guessed: a lightweight tag is a commit, an annotated tag names a commit, anything else that exists is `Other`.
//!
//! Pattern: Strategy (a kind behind `RemoteRead`) over Facade (`run_act`).

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use fs_core_time::Utc;
use fs_module_git::{
    ActRefusal, Answer, CommitId, Cost, HostRefusal, HostRepo, Pending, PendingWhy, RefName,
    RemoteRead, RemoteRef, is_branch_or_tag,
};

use super::LocalActs;
use crate::act_command::run_act;

/// A scratch repository that is removed when it goes out of scope.
pub(super) struct Probe(pub(super) PathBuf);

impl Drop for Probe {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl LocalActs {
    pub(super) fn probe(&self) -> Result<Probe, ActRefusal> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // the git folder of THIS repository, whatever its shape (a bare repository has no `.git` below it)
        let git_dir = self.local_run(&["rev-parse", "--absolute-git-dir"], None)?;
        if !git_dir.success || git_dir.stdout.trim().is_empty() {
            return Err(ActRefusal::Failed);
        }
        let folder = PathBuf::from(git_dir.stdout.trim())
            .join(format!("fs-probe-{}-{nanos}", std::process::id()));
        let probe = Probe(folder);
        // the folder is made here, exclusively: a name that exists already is never reused
        std::fs::create_dir(&probe.0).map_err(|_| ActRefusal::Failed)?;
        let made = self.local_run(&["init", "--bare", "-q", &probe.0.to_string_lossy()], None)?;
        if made.success {
            Ok(probe)
        } else {
            Err(ActRefusal::Failed)
        }
    }

    /// What type the object `id` of the tag `name` has, and for a tag object the type and id it names: read from a probe fetch.
    fn classify_tag(&self, url: &str, name: &RefName, id: &str) -> Result<RemoteRef, ActRefusal> {
        let probe = self.probe()?;
        let spec = format!("+{name}:refs/probe/tag");
        let fetched = self.net_run_in(
            url,
            &probe.0,
            &[
                "fetch",
                "-q",
                "--no-tags",
                "--depth=1",
                "--filter=tree:0",
                url,
                &spec,
            ],
            None,
            120,
        )?;
        if !fetched.success {
            return Err(ActRefusal::Failed);
        }
        // an object the filtered fetch left out (a tree) is none of the two kinds we accept: it exists, so it is `Other`
        let Ok(kind) = self.in_probe(&probe, &["cat-file", "-t", id]) else {
            return Ok(RemoteRef::Other);
        };
        let id = CommitId::new(id).map_err(|_| ActRefusal::Failed)?;
        match kind.trim() {
            "commit" => Ok(RemoteRef::Commit(id)),
            "tag" => {
                let body = self.in_probe(&probe, &["cat-file", "-p", id.as_str()])?;
                let mut lines = body.lines();
                let object = lines.next().and_then(|l| l.strip_prefix("object "));
                let kind = lines.next().and_then(|l| l.strip_prefix("type "));
                match (object.map(CommitId::new), kind) {
                    (Some(Ok(commit)), Some("commit")) => {
                        Ok(RemoteRef::AnnotatedTag { tag: id, commit })
                    }
                    _ => Ok(RemoteRef::Other),
                }
            }
            _ => Ok(RemoteRef::Other),
        }
    }

    /// A read of the probe repository: LOCAL only, no network, so no lease or token reaches it.
    fn in_probe(&self, probe: &Probe, args: &[&str]) -> Result<String, ActRefusal> {
        let ran = run_act(&self.git, &probe.0, args, None, None, 60)?;
        if ran.success {
            Ok(ran.stdout)
        } else {
            Err(ActRefusal::Failed)
        }
    }

    fn read_remote_ref(
        &self,
        to: &HostRepo,
        full_ref: &RefName,
    ) -> Result<Option<RemoteRef>, ActRefusal> {
        let url = self.remotes.url_of(to)?;
        self.checked_repository()?;
        let lines = self.remote_lines(&url, full_ref)?;
        // ONLY the exact name counts: ls-remote matches by a trailing pattern, other refs may come with it.
        let Some((id, _)) = lines.iter().find(|(_, n)| n == full_ref.as_str()) else {
            return Ok(None);
        };
        if full_ref.as_str().starts_with("refs/heads/") {
            return Ok(Some(RemoteRef::Commit(
                CommitId::new(id).map_err(|_| ActRefusal::Failed)?,
            )));
        }
        self.classify_tag(&url, full_ref, id).map(Some)
    }
}

#[async_trait]
impl RemoteRead for LocalActs {
    async fn remote_ref(&self, to: &HostRepo, full_ref: &RefName) -> Answer<Option<RemoteRef>> {
        if !is_branch_or_tag(full_ref) {
            return Answer::Refused(HostRefusal::NotFound);
        }
        match self.read_remote_ref(to, full_ref) {
            Ok(value) => Answer::Facts {
                value,
                read_at: now(),
                cost: Cost(1),
            },
            Err(ActRefusal::ForeignRemote | ActRefusal::UnsafeConfig) => {
                Answer::Refused(HostRefusal::Forbidden)
            }
            Err(_) => Answer::Pending(Pending {
                why: PendingWhy::UnreachableForNow,
                until: None,
            }),
        }
    }
}

fn now() -> Utc {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Utc::from_millis(millis)
}
