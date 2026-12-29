//! The rows that gix answers without a process: open the repository in isolation, resolve a ref to a commit, ask for the merge base.
//!
//! Pattern: Adapter (the gix calls behind the same checked values and the same refusals as the git command rows); the git command stays
//! the row of every word gix cannot answer yet (CUT-git D3).

use std::path::Path;

use fs_module_git::{CommitId, GitRefusal};

/// The repository exactly at `root`, opened with NO system or global config, no environment, no replace objects and no commit-graph (a crafted graph could give a commit parents the objects do not have): nothing of the
/// machine's or the repository's own settings can reach a command or the network here (rule G5).
pub(crate) fn open(root: &Path) -> Result<gix::Repository, GitRefusal> {
    // A `.git` FILE or LINK can point outside the folder: refused before gix looks (rules M2, M3).
    if std::fs::symlink_metadata(root.join(".git")).is_ok_and(|meta| !meta.is_dir()) {
        return Err(GitRefusal::NotARepository);
    }
    // No replace refs, whatever the repository's own config says (a planted `refs/replace/..` must not change an answer).
    let options = gix::open::Options::isolated()
        .open_path_as_is(true)
        .config_overrides([
            "core.useReplaceRefs=false",
            "gitoxide.objects.noReplace=true",
        ]);
    let repo = gix::open_opts(root, options).map_err(|_| GitRefusal::NotARepository)?;
    // A shallow repository has a cut history: the merge base of a cut history can lie, so it is not read here.
    if repo.is_shallow().map_err(|_| GitRefusal::Failed)? {
        return Err(GitRefusal::NotARepository);
    }
    let here = std::fs::canonicalize(root).map_err(|_| GitRefusal::NotARepository)?;
    let found = std::fs::canonicalize(repo.git_dir()).map_err(|_| GitRefusal::NotARepository)?;
    if found == here.join(".git") || found == here {
        Ok(repo)
    } else {
        Err(GitRefusal::NotARepository)
    }
}

/// The commit a spec names (`<spec>^{commit}` is peeled here), or `None` when there is none.
pub(crate) fn commit_of(
    repo: &gix::Repository,
    spec: &str,
) -> Result<Option<CommitId>, GitRefusal> {
    let Ok(id) = repo.rev_parse_single(spec) else {
        return Ok(None);
    };
    let Ok(commit) = id.object().and_then(|o| Ok(o.peel_to_commit()?)) else {
        return Ok(None);
    };
    CommitId::new(&commit.id.to_string())
        .map(Some)
        .map_err(|_| GitRefusal::Failed)
}

/// The merge base of two known commits: `None` when the histories share no commit.
pub(crate) fn merge_base(
    repo: &gix::Repository,
    a: &CommitId,
    b: &CommitId,
) -> Result<Option<CommitId>, GitRefusal> {
    let parse = |c: &CommitId| {
        gix::ObjectId::from_hex(c.as_str().as_bytes()).map_err(|_| GitRefusal::Failed)
    };
    let base = repo
        .merge_base(parse(a)?, parse(b)?)
        .map_err(|_| GitRefusal::Failed)?;
    base.map(|id| CommitId::new(&id.to_string()).map_err(|_| GitRefusal::Failed))
        .transpose()
}
