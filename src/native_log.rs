//! The log row on gix: the commits of a range as checked facts, bounded, with the same refusals as the command row.
//!
//! Pattern: Adapter (a gix revision walk behind `GitRead::log`); the order is the pure `order::newest_first`, not the walk's own.

use fs_kernel_types::Utc;
use fs_module_git::{CommitFact, CommitId, CommitRange, GitRefusal, Identity, Limit, Subject};

fn utf8(bytes: &[u8]) -> Result<&str, GitRefusal> {
    std::str::from_utf8(bytes).map_err(|_| GitRefusal::Oversize)
}

fn id_of(id: gix::ObjectId) -> Result<CommitId, GitRefusal> {
    CommitId::new(&id.to_string()).map_err(|_| GitRefusal::Oversize)
}

fn instant(seconds: i64) -> Result<Utc, GitRefusal> {
    seconds
        .checked_mul(1000)
        .map(Utc::from_millis)
        .ok_or(GitRefusal::Oversize)
}

fn identity(who: &gix::actor::SignatureRef<'_>) -> Result<Identity, GitRefusal> {
    Identity::new(utf8(who.name)?, utf8(who.email)?).map_err(|_| GitRefusal::Oversize)
}

fn fact(commit: &gix::Commit<'_>) -> Result<CommitFact, GitRefusal> {
    let author = commit.author().map_err(|_| GitRefusal::Oversize)?;
    let committer = commit.committer().map_err(|_| GitRefusal::Oversize)?;
    let message = commit.message().map_err(|_| GitRefusal::Oversize)?;
    let parents = commit
        .parent_ids()
        .map(|p| id_of(p.detach()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(CommitFact {
        id: id_of(commit.id)?,
        parents,
        author: identity(&author)?,
        committer: identity(&committer)?,
        authored_at: instant(author.time().map_err(|_| GitRefusal::Oversize)?.seconds)?,
        committed_at: instant(committer.time().map_err(|_| GitRefusal::Oversize)?.seconds)?,
        subject: Subject::new(utf8(message.summary().as_ref())?)
            .map_err(|_| GitRefusal::Oversize)?,
    })
}

/// The facts of `base..head` (all of `head` without a base), at most `limit`; one more than the limit is `TooMany`. Unordered.
pub(crate) fn facts(
    repo: &gix::Repository,
    range: &CommitRange,
    limit: Limit,
) -> Result<Vec<CommitFact>, GitRefusal> {
    let parse = |c: &CommitId| {
        gix::ObjectId::from_hex(c.as_str().as_bytes()).map_err(|_| GitRefusal::Failed)
    };
    let mut walk = repo.rev_walk([parse(range.head())?]);
    if let Some(base) = range.base() {
        walk = walk.with_hidden([parse(base)?]);
    }
    let mut out = Vec::new();
    for step in walk.all().map_err(|_| GitRefusal::Failed)? {
        let info = step.map_err(|_| GitRefusal::Failed)?;
        if out.len() == limit.get() as usize {
            return Err(GitRefusal::TooMany { limit: limit.get() });
        }
        // A commit that cannot be read as a commit is a damaged or hostile history: the whole answer is refused, never cut.
        let commit = repo
            .find_commit(info.id)
            .map_err(|_| GitRefusal::Oversize)?;
        out.push(fact(&commit)?);
    }
    Ok(out)
}
