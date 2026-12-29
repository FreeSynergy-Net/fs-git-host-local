//! What an act says after it ran: the porcelain report of a failed push as a stable refusal, and the read-back check of the remote's head.
//!
//! Pattern: pure functions over text and values (rows without a repository).

use fs_module_git::{ActRefusal, CommitId, Pushed, RefName};

/// The porcelain report of a failed push, as a stable refusal: only a `[rejected]` or `[remote rejected]` line is a clean refusal.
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
        // no clean `[rejected]` line: the push may have been accepted
        ActRefusal::Unconfirmed
    }
}

/// The remote's head after the act must be the new commit. A read-back that fails or shows another head after an accepted push is
/// `Unconfirmed`: the remote may have changed, the caller stops and reads it.
pub(crate) fn confirm(
    now: Result<Option<CommitId>, ActRefusal>,
    reference: &RefName,
    old: Option<CommitId>,
    new: &CommitId,
) -> Result<Pushed, ActRefusal> {
    match now {
        Ok(Some(head)) if &head == new => Ok(Pushed {
            reference: reference.clone(),
            old,
            new: new.clone(),
        }),
        _ => Err(ActRefusal::Unconfirmed),
    }
}

#[cfg(test)]
mod tests {
    use fs_module_git::{ActRefusal, CommitId, RefName};

    use super::{confirm, refusal_of};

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
            ("", ActRefusal::Unconfirmed),
            ("nonsense", ActRefusal::Unconfirmed),
            (
                "fatal: unable to access (connection lost)",
                ActRefusal::Unconfirmed,
            ),
        ] {
            assert_eq!(refusal_of(report), wanted, "{report:?}");
        }
    }

    #[test]
    fn a_read_back_that_does_not_show_the_new_head_is_unconfirmed() {
        let new = CommitId::new(&"a".repeat(40)).expect("id");
        let other = CommitId::new(&"b".repeat(40)).expect("id");
        let name = RefName::full("refs/heads/x").expect("ref");
        assert!(confirm(Ok(Some(new.clone())), &name, None, &new).is_ok());
        for now in [Ok(Some(other)), Ok(None), Err(ActRefusal::Failed)] {
            assert_eq!(
                confirm(now, &name, None, &new),
                Err(ActRefusal::Unconfirmed)
            );
        }
    }
}
