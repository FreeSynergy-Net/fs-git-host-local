//! What `LocalActs` asks the remote and how it pushes: the heads of a ref (`ls-remote`) and the one explicit refspec push with its optional
//! lease. Child module of `acts`.
//!
//! Pattern: Template Method steps of an act.

use fs_module_git::{ActRefusal, CommitId, RefName};

use super::{ACT_SECONDS, LocalActs};
use crate::act_report::refusal_of;

impl LocalActs {
    /// The remote's heads of `reference` as `(id, name)` lines (`name^{}` is the peeled commit of a tag).
    pub(crate) fn remote_lines(
        &self,
        url: &str,
        reference: &RefName,
    ) -> Result<Vec<(String, String)>, ActRefusal> {
        let peeled = format!("{reference}^{{}}");
        let ran = self.net_run(
            url,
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

    pub(super) fn head_on_remote(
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
    pub(super) fn between_read_and_push(&self) {
        #[cfg(feature = "kit")]
        if let Some(between) = &self.between {
            between();
        }
    }

    /// The push itself: ONE refspec, optionally a lease on the expected head. The answer is read back from the remote.
    pub(super) fn push(
        &self,
        url: &str,
        spec: &str,
        lease: Option<&str>,
    ) -> Result<(), ActRefusal> {
        self.between_read_and_push();
        let lease_arg = lease.map(|l| format!("--force-with-lease={l}"));
        let mut args = vec!["push", "--porcelain"];
        if let Some(arg) = &lease_arg {
            args.push(arg);
        }
        args.extend([url, spec]);
        // Once the network part has started, only a porcelain `[rejected]` line is a clean refusal: a timeout, a lost connection or
        // any other end may already have been accepted by the remote.
        let ran = match self.net_run(url, &args, None, self.push_seconds) {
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
