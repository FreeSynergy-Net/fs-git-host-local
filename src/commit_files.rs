//! `LocalActs` as a `git.commit` kind: ONE commit from files given as bytes, built with git plumbing in a scratch index inside the git folder
//! of the registered repository. The blobs are hashed with `--no-filters` (no attribute, no clean filter), the index is a scratch file (the
//! repository's own index and working tree are never read or written), every file has mode 100644, the author and committer are the identity
//! the kind is registered with. No ref moves and nothing is pushed.
//!
//! Pattern: Strategy (a kind behind `GitCommit`) over Facade (`run_act_env`).

use std::path::Path;

use fs_module_git::{ActRefusal, CommitId, GitCommit, SetName, Subject, TreeChange};

use super::LocalActs;
use crate::act_command::{ActRan, run_act_env};

const SECONDS: u64 = 120;

impl LocalActs {
    fn plumbing(
        &self,
        index: &Path,
        args: &[&str],
        who: Option<(&str, &str)>,
    ) -> Result<ActRan, ActRefusal> {
        let ran = run_act_env(
            &self.git,
            self.path.as_path(),
            args,
            who,
            None,
            SECONDS,
            &[("GIT_INDEX_FILE", index)],
        )?;
        if ran.success {
            Ok(ran)
        } else {
            Err(ActRefusal::Failed)
        }
    }

    fn build_commit(
        &self,
        parent: Option<&CommitId>,
        change: &TreeChange,
        message: &Subject,
        who: (&str, &str),
    ) -> Result<CommitId, ActRefusal> {
        self.checked_repository()?;
        if let Some(parent) = parent {
            self.known(parent)?;
        }
        // a removal names a FILE of the parent: a missing path or a folder is refused, never the silent no-op of `--force-remove`
        for path in change.removes() {
            let text = std::str::from_utf8(path.as_bytes()).map_err(|_| ActRefusal::Failed)?;
            let kind = parent.and_then(|parent| {
                self.local_run(&["cat-file", "-t", &format!("{parent}:{text}")], None)
                    .ok()
                    .filter(|ran| ran.success)
            });
            if kind.is_none_or(|ran| ran.stdout.trim() != "blob") {
                return Err(ActRefusal::UnknownPath);
            }
        }
        let scratch = self.probe()?;
        let index = scratch.0.join("index");
        if let Some(parent) = parent {
            self.plumbing(&index, &["read-tree", parent.as_str()], None)?;
        }
        for (n, (path, bytes)) in change.files().iter().enumerate() {
            let text = std::str::from_utf8(path.as_bytes()).map_err(|_| ActRefusal::Failed)?;
            let source = scratch.0.join(format!("blob-{n}"));
            std::fs::write(&source, bytes).map_err(|_| ActRefusal::Failed)?;
            let hashed = self.plumbing(
                &index,
                &[
                    "hash-object",
                    "-w",
                    "--no-filters",
                    &source.to_string_lossy(),
                ],
                None,
            )?;
            let id = hashed.stdout.trim();
            CommitId::new(id).map_err(|_| ActRefusal::Failed)?;
            self.plumbing(
                &index,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("100644,{id},{text}"),
                ],
                None,
            )?;
        }
        for path in change.removes() {
            let text = std::str::from_utf8(path.as_bytes()).map_err(|_| ActRefusal::Failed)?;
            self.plumbing(
                &index,
                &["update-index", "--force-remove", "--", text],
                None,
            )?;
        }
        let tree = self.plumbing(&index, &["write-tree"], None)?;
        let tree = tree.stdout.trim().to_owned();
        let mut args = vec!["commit-tree", tree.as_str()];
        if let Some(parent) = parent {
            args.extend(["-p", parent.as_str()]);
        }
        args.extend(["-m", message.as_str()]);
        let made = self.plumbing(&index, &args, Some(who))?;
        CommitId::new(made.stdout.trim()).map_err(|_| ActRefusal::Failed)
    }
}

impl GitCommit for LocalActs {
    fn commit_files(
        &self,
        parent: Option<&CommitId>,
        change: &TreeChange,
        message: &Subject,
    ) -> Result<CommitId, ActRefusal> {
        let Some(identity) = &self.identity else {
            return Err(ActRefusal::DeclaredAway(SetName::GitCommit));
        };
        self.build_commit(parent, change, message, (identity.name(), identity.email()))
    }
}

impl fs_module_git::GitFetch for LocalActs {
    fn fetch_head(
        &self,
        from: &fs_module_git::HostRepo,
        branch: &fs_module_git::Branch,
    ) -> Result<Option<CommitId>, ActRefusal> {
        let url = self.remotes.url_of(from)?;
        self.checked_repository()?;
        let name = branch.name();
        let Some((id, _)) = self
            .remote_lines(&url, name)?
            .into_iter()
            .find(|(_, n)| n == name.as_str())
        else {
            return Ok(None);
        };
        let id = CommitId::new(&id).map_err(|_| ActRefusal::Failed)?;
        let ran = self.net_run(
            &url,
            &[
                "fetch",
                "-q",
                "--no-tags",
                "--no-write-fetch-head",
                &url,
                name.as_str(),
            ],
            None,
            SECONDS,
        )?;
        if !ran.success {
            return Err(ActRefusal::Failed);
        }
        // the head moved between the read of the name and the fetch: the objects of the id we read are not here
        self.known(&id).map_err(|_| ActRefusal::Raced)?;
        Ok(Some(id))
    }
}
