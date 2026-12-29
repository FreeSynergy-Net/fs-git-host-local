//! What an act says after it ran: the porcelain report of a failed push as a stable refusal, and the read-back check of the remote's head.
//!
//! Pattern: pure functions over text and values (rows without a repository).

use fs_module_git::{ActRefusal, CommitId, Pushed, RefName};

/// The porcelain report of a failed push, as a stable refusal.
pub(crate) fn refusal_of(report: &str) -> ActRefusal {
    if report.contains("stale info") || report.contains("fetch first") {
        ActRefusal::Raced
    } else if report.contains("non-fast-forward") {
        ActRefusal::NotFastForward
    } else if report.contains("already exists") {
        ActRefusal::TagExists
    } else if report.contains("rejected") {
        ActRefusal::HostRefused
    } else {
        ActRefusal::Failed
    }
}

/// The remote's head after the act must be the new commit, else the act did not do what it said.
pub(crate) fn confirm(
    now: Option<CommitId>,
    reference: &RefName,
    old: Option<CommitId>,
    new: &CommitId,
) -> Result<Pushed, ActRefusal> {
    if now.as_ref() == Some(new) {
        Ok(Pushed {
            reference: reference.clone(),
            old,
            new: new.clone(),
        })
    } else {
        Err(ActRefusal::Failed)
    }
}

#[cfg(test)]
mod tests {
    use fs_module_git::ActRefusal;

    use super::refusal_of;

    #[test]
    fn every_porcelain_word_has_its_refusal() {
        for (report, wanted) in [
            (
                "!\trefs/heads/x:refs/heads/x\t[rejected] (stale info)\n",
                ActRefusal::Raced,
            ),
            (
                "!\trefs/heads/x:refs/heads/x\t[rejected] (fetch first)\n",
                ActRefusal::Raced,
            ),
            (
                "!\trefs/heads/x:refs/heads/x\t[rejected] (non-fast-forward)\n",
                ActRefusal::NotFastForward,
            ),
            (
                "!\trefs/tags/v:refs/tags/v\t[rejected] (already exists)\n",
                ActRefusal::TagExists,
            ),
            (
                "!\trefs/heads/x:refs/heads/x\t[remote rejected] (protected branch hook declined)\n",
                ActRefusal::HostRefused,
            ),
            ("", ActRefusal::Failed),
            ("nonsense", ActRefusal::Failed),
        ] {
            assert_eq!(refusal_of(report), wanted, "{report:?}");
        }
    }
}
