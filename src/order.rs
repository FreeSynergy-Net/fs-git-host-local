//! The one order of a log: topological (a commit after all its children that are in the list), newest first, ties by committer time and
//! then id. git's own `--date-order` leaves equal times unspecified; two kinds must give the same list.
//!
//! Pattern: pure function over values (no process, no clock).

use std::collections::{BTreeMap, BTreeSet};

use fs_kernel_git::{CommitFact, CommitId};

/// Order `facts`; a parent that is not in the list is simply not waited for.
#[must_use]
pub(crate) fn newest_first(facts: Vec<CommitFact>) -> Vec<CommitFact> {
    let ids: BTreeSet<CommitId> = facts.iter().map(|f| f.id.clone()).collect();
    // how many children (inside the list) each commit still waits for
    let mut waiting: BTreeMap<CommitId, usize> = facts.iter().map(|f| (f.id.clone(), 0)).collect();
    for fact in &facts {
        for parent in fact.parents.iter().filter(|p| ids.contains(*p)) {
            *waiting.entry(parent.clone()).or_default() += 1;
        }
    }
    let mut by_id: BTreeMap<CommitId, CommitFact> =
        facts.into_iter().map(|f| (f.id.clone(), f)).collect();
    let mut out = Vec::with_capacity(by_id.len());
    loop {
        let next = by_id
            .values()
            .filter(|f| waiting.get(&f.id).copied().unwrap_or(0) == 0)
            .max_by(|a, b| {
                a.committed_at
                    .cmp(&b.committed_at)
                    .then_with(|| a.id.cmp(&b.id))
            })
            .map(|f| f.id.clone());
        // a cycle cannot exist in git; if the list were broken, the rest goes out in id order rather than looping
        let Some(id) = next.or_else(|| by_id.keys().next_back().cloned()) else {
            break;
        };
        let Some(fact) = by_id.remove(&id) else {
            break;
        };
        for parent in fact.parents.iter().filter(|p| ids.contains(*p)) {
            if let Some(n) = waiting.get_mut(parent) {
                *n = n.saturating_sub(1);
            }
        }
        out.push(fact);
    }
    out
}

#[cfg(test)]
mod tests {
    use fs_kernel_git::{Identity, Subject};
    use fs_kernel_types::Utc;

    use super::*;

    fn id(n: u8) -> CommitId {
        CommitId::new(&format!("{n:02x}").repeat(20)).unwrap()
    }

    fn fact(n: u8, parents: &[u8], time: i64) -> CommitFact {
        let who = Identity::new("FreeSynergy", "support@freesynergy.net").unwrap();
        CommitFact {
            id: id(n),
            parents: parents.iter().copied().map(id).collect(),
            author: who.clone(),
            committer: who,
            authored_at: Utc::from_millis(time),
            committed_at: Utc::from_millis(time),
            subject: Subject::new("s").unwrap(),
        }
    }

    fn ids(list: &[CommitFact]) -> Vec<CommitId> {
        list.iter().map(|f| f.id.clone()).collect()
    }

    /// Intended mutants: ties broken by the smaller id; a parent listed before its child because its time is newer.
    #[test]
    fn ties_go_by_time_then_the_larger_id_and_a_parent_never_comes_before_its_child() {
        // a diamond: 1 <- 2, 1 <- 3, merge 4 of 2 and 3; 2 and 3 have the SAME time, 1 has a NEWER time than its children (clock skew)
        let list = vec![
            fact(1, &[], 900),
            fact(2, &[1], 500),
            fact(3, &[1], 500),
            fact(4, &[2, 3], 600),
        ];
        assert_eq!(ids(&newest_first(list)), [id(4), id(3), id(2), id(1)]);
    }

    #[test]
    fn a_parent_outside_the_list_is_not_waited_for() {
        let list = vec![fact(5, &[9], 100), fact(6, &[5], 200)];
        assert_eq!(ids(&newest_first(list)), [id(6), id(5)]);
    }
}
