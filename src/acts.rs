//! `LocalActs`: the set `git.act` for a repository on disk, by the OS git in the sanitized environment of `act_command.rs`. Every word
//! is ONE explicit refspec to the URL of a reviewed remote; the type has no argument for an unleased force, a delete, `--tags`, `--all` or
//! `--mirror`. A fast-forward is a lease on the expected head (a compare-and-swap on the remote), after the ancestor check.
//!
//! Pattern: Strategy (a kind behind `GitAct`) over Facade (`run_act`).

use fs_module_git::{
    ActRefusal, Branch, CommitId, GitAct, GitRead, GitRefusal, HostRepo, Pushed, RefName, RepoPath,
    TagRequest, UnreviewedBranch,
};

use crate::act_command::{ActRan, Helper, Net, run_act};
use crate::act_config::check_git_dir;
use crate::act_report::{confirm, refusal_of};
use crate::command::GitBinary;
use crate::local::LocalRepository;
use crate::remotes::{Lease, Remotes};

/// The seconds one git run of an act may take.
const ACT_SECONDS: u64 = 120;

/// The acts on one local repository towards the reviewed remotes.
pub struct LocalActs {
    path: RepoPath,
    git: GitBinary,
    remotes: Remotes,
    helper: Helper,
    lease: Box<dyn Lease>,
    /// The author and committer of the commits this kind builds (`git.commit`); none: that set is declared away.
    pub(crate) identity: Option<fs_module_git::Identity>,
    pub(crate) push_seconds: u64,
    /// Rows only: runs between the read of the remote's head and the push (the remote moves here).
    #[cfg(feature = "kit")]
    pub(crate) between: Option<Box<dyn Fn() + Send + Sync>>,
}

impl LocalActs {
    /// The acts of the repository at `path`, with this git program, these reviewed remotes, the one credential helper and the lease.
    #[must_use]
    pub fn new(
        path: RepoPath,
        git: GitBinary,
        remotes: Remotes,
        helper: Helper,
        lease: Box<dyn Lease>,
    ) -> Self {
        Self {
            path,
            git,
            remotes,
            helper,
            lease,
            identity: None,
            push_seconds: ACT_SECONDS,
            #[cfg(feature = "kit")]
            between: None,
        }
    }

    /// The identity of the commits `commit_files` builds (never an argument of the call).
    #[must_use]
    pub fn with_identity(mut self, identity: fs_module_git::Identity) -> Self {
        self.identity = Some(identity);
        self
    }

    pub(crate) fn checked_repository(&self) -> Result<(), ActRefusal> {
        check_git_dir(self.path.as_path())
    }

    fn known(&self, commit: &CommitId) -> Result<(), ActRefusal> {
        let reader = LocalRepository::new(self.path.clone(), self.git.clone());
        match reader.ancestor(commit, commit) {
            Ok(_) => Ok(()),
            Err(GitRefusal::UnknownCommit) => Err(ActRefusal::UnknownCommit),
            Err(_) => Err(ActRefusal::Failed),
        }
    }

    pub(crate) fn net_run(
        &self,
        args: &[&str],
        identity: Option<(&str, &str)>,
        seconds: u64,
    ) -> Result<ActRan, ActRefusal> {
        self.net_run_in(self.path.as_path(), args, identity, seconds)
    }

    /// The same, with git started in another folder (the probe folder of a remote read).
    pub(crate) fn net_run_in(
        &self,
        folder: &std::path::Path,
        args: &[&str],
        identity: Option<(&str, &str)>,
        seconds: u64,
    ) -> Result<ActRan, ActRefusal> {
        let token = self.lease.token()?;
        let net = Net {
            helper: &self.helper,
            token: &token,
            allow_file: self.remotes.allows_file(),
            organisations: self.remotes.organisation_list(),
        };
        run_act(&self.git, folder, args, identity, Some(&net), seconds)
    }

    fn local_run(
        &self,
        args: &[&str],
        identity: Option<(&str, &str)>,
    ) -> Result<ActRan, ActRefusal> {
        run_act(
            &self.git,
            self.path.as_path(),
            args,
            identity,
            None,
            ACT_SECONDS,
        )
    }

    /// The remote's heads of `reference` as `(id, name)` lines (`name^{}` is the peeled commit of a tag).
    pub(crate) fn remote_lines(
        &self,
        url: &str,
        reference: &RefName,
    ) -> Result<Vec<(String, String)>, ActRefusal> {
        let peeled = format!("{reference}^{{}}");
        let ran = self.net_run(
            &["ls-remote", url, reference.as_str(), &peeled],
            None,
            ACT_SECONDS,
        )?;
        if !ran.success {
            return Err(ActRefusal::Failed);
        }
        Ok(ran
            .stdout
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(id, name)| (id.to_owned(), name.to_owned()))
            .collect())
    }

    fn head_on_remote(
        &self,
        url: &str,
        reference: &RefName,
    ) -> Result<Option<CommitId>, ActRefusal> {
        let lines = self.remote_lines(url, reference)?;
        lines
            .iter()
            .find(|(_, name)| name == reference.as_str())
            .map(|(id, _)| CommitId::new(id).map_err(|_| ActRefusal::Failed))
            .transpose()
    }

    #[cfg_attr(not(feature = "kit"), allow(clippy::unused_self))]
    fn between_read_and_push(&self) {
        #[cfg(feature = "kit")]
        if let Some(between) = &self.between {
            between();
        }
    }

    /// The push itself: ONE refspec, optionally a lease on the expected head. The answer is read back from the remote.
    fn push(&self, url: &str, spec: &str, lease: Option<&str>) -> Result<(), ActRefusal> {
        self.between_read_and_push();
        let lease_arg = lease.map(|l| format!("--force-with-lease={l}"));
        let mut args = vec!["push", "--porcelain"];
        if let Some(arg) = &lease_arg {
            args.push(arg);
        }
        args.extend([url, spec]);
        // Once the network part has started, only a porcelain `[rejected]` line is a clean refusal: a timeout, a lost connection or
        // any other end may already have been accepted by the remote.
        let ran = match self.net_run(&args, None, self.push_seconds) {
            Ok(ran) => ran,
            Err(ActRefusal::TimedOut) => return Err(ActRefusal::Unconfirmed),
            Err(other) => return Err(other),
        };
        if ran.success {
            return Ok(());
        }
        Err(refusal_of(&ran.stdout))
    }
}

#[path = "commit_files.rs"]
mod commit_files;
#[path = "remote_read.rs"]
mod remote_read;

impl GitAct for LocalActs {
    fn push_branch(
        &self,
        to: &HostRepo,
        branch: &UnreviewedBranch,
        expected_old: Option<&CommitId>,
        commit: &CommitId,
    ) -> Result<Pushed, ActRefusal> {
        let url = self.remotes.url_of(to)?;
        self.checked_repository()?;
        self.known(commit)?;
        if self.head_on_remote(&url, branch.name())?.as_ref() != expected_old {
            return Err(ActRefusal::Raced);
        }
        let lease = format!(
            "{}:{}",
            branch.name(),
            expected_old.map_or("", CommitId::as_str)
        );
        self.push(&url, &format!("{commit}:{}", branch.name()), Some(&lease))?;
        confirm(
            self.head_on_remote(&url, branch.name()),
            branch.name(),
            expected_old.cloned(),
            commit,
        )
    }

    fn advance_fast_forward(
        &self,
        to: &HostRepo,
        branch: &Branch,
        expected_old: &CommitId,
        new: &CommitId,
    ) -> Result<Pushed, ActRefusal> {
        let url = self.remotes.url_of(to)?;
        self.checked_repository()?;
        self.known(expected_old)?;
        self.known(new)?;
        let reader = LocalRepository::new(self.path.clone(), self.git.clone());
        match reader.ancestor(expected_old, new) {
            Ok(answer) if answer.is_ancestor => {}
            Ok(_) => return Err(ActRefusal::NotFastForward),
            Err(_) => return Err(ActRefusal::Failed),
        }
        if self.head_on_remote(&url, branch.name())?.as_ref() != Some(expected_old) {
            return Err(ActRefusal::Raced);
        }
        let lease = format!("{}:{expected_old}", branch.name());
        self.push(&url, &format!("{new}:{}", branch.name()), Some(&lease))?;
        confirm(
            self.head_on_remote(&url, branch.name()),
            branch.name(),
            Some(expected_old.clone()),
            new,
        )
    }

    fn tag_annotated(&self, to: &HostRepo, tag: &TagRequest) -> Result<Pushed, ActRefusal> {
        let url = self.remotes.url_of(to)?;
        self.checked_repository()?;
        self.known(&tag.commit)?;
        if !self.remote_lines(&url, tag.name())?.is_empty() {
            return Err(ActRefusal::TagExists);
        }
        let short = tag.name().as_str().trim_start_matches("refs/tags/");
        // A local tag of the same name (at any commit) is never reused or moved.
        let local = self.local_run(
            &[
                "rev-parse",
                "-q",
                "--verify",
                "--end-of-options",
                tag.name().as_str(),
            ],
            None,
        )?;
        if local.success {
            return Err(ActRefusal::TagExists);
        }
        let who = (tag.tagger.name(), tag.tagger.email());
        let made = self.local_run(
            &[
                "tag",
                "-a",
                "-m",
                tag.message.as_str(),
                "--end-of-options",
                short,
                tag.commit.as_str(),
            ],
            Some(who),
        )?;
        if !made.success {
            return Err(ActRefusal::TagExists);
        }
        let name = tag.name();
        // The local tag we made goes only when the remote CLEARLY refused; after a push that succeeded, or one that may have been
        // accepted (`Unconfirmed`), it stays.
        if let Err(refusal) = self.push(&url, &format!("{name}:{name}"), Some(&format!("{name}:")))
        {
            if refusal != ActRefusal::Unconfirmed {
                let _ = self.local_run(&["tag", "-d", "--end-of-options", short], None);
            }
            return Err(refusal);
        }
        let on_remote = self
            .remote_lines(&url, name)
            .map_err(|_| ActRefusal::Unconfirmed)?
            .into_iter()
            .any(|(id, n)| n.ends_with("^{}") && id == tag.commit.as_str());
        if on_remote {
            Ok(Pushed {
                reference: name.clone(),
                old: None,
                new: tag.commit.clone(),
            })
        } else {
            Err(ActRefusal::Unconfirmed)
        }
    }
}
