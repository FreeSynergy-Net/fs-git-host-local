//! `LocalRepository`: the set `git.read` for a repository on disk, through the git command ([`crate::command`]); the first head of this
//! kind is the git CLI row of every operation (CUT-git D3), gix replaces a row when it can do it.
//!
//! Pattern: Strategy (a kind of `GitRead`) over the sanitized command; all text that comes back is parsed into checked values and a text
//! that is refused makes the whole answer `Oversize` (a hostile history is not shown cut).

use fs_kernel_git::{
    Ancestry, Change, ChangedPath, CommitFact, CommitId, CommitRange, GitRead, GitRefusal,
    Identity, Limit, RefName, RepoPath, Subject, TreePath,
};
use fs_kernel_types::Utc;

use crate::command::{GitBinary, Ran, run};
use crate::order::newest_first;

/// A repository on disk and the git program that reads it.
#[derive(Clone, Debug)]
pub struct LocalRepository {
    path: RepoPath,
    git: GitBinary,
}

const LOG_FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%cn%x1f%ce%x1f%at%x1f%ct%x1f%s";

impl LocalRepository {
    /// The repository at `path`, read with `git`. Nothing is opened until a word is asked.
    #[must_use]
    pub fn new(path: RepoPath, git: GitBinary) -> Self {
        Self { path, git }
    }

    fn git(&self, args: &[&str]) -> Result<Ran, GitRefusal> {
        run(&self.git, self.path.as_path(), args)
    }

    /// A repository we read: a plain git directory exactly at `path`. A `.git` FILE or LINK (`gitdir:` or a link pointing somewhere else) is
    /// refused (it can point outside), and the git directory git finds must be `path/.git` itself (or `path` for a bare repository): a plain
    /// folder inside another repository would otherwise read the parent (Advisor4 M2, M3).
    fn open(&self) -> Result<(), GitRefusal> {
        let root = self.path.as_path();
        if std::fs::symlink_metadata(root.join(".git")).is_ok_and(|meta| !meta.is_dir()) {
            return Err(GitRefusal::NotARepository);
        }
        let ran = self.git(&["rev-parse", "--absolute-git-dir"])?;
        if !ran.success {
            return Err(GitRefusal::NotARepository);
        }
        let found = std::fs::canonicalize(text(&ran.stdout)?.trim())
            .map_err(|_| GitRefusal::NotARepository)?;
        let here = std::fs::canonicalize(root).map_err(|_| GitRefusal::NotARepository)?;
        if found == here.join(".git") || found == here {
            Ok(())
        } else {
            Err(GitRefusal::NotARepository)
        }
    }

    fn known(&self, id: &CommitId) -> Result<(), GitRefusal> {
        let spec = format!("{id}^{{commit}}");
        let ran = self.git(&["cat-file", "-e", "--end-of-options", &spec])?;
        if ran.success {
            Ok(())
        } else {
            Err(GitRefusal::UnknownCommit)
        }
    }

    fn check_range(&self, range: &CommitRange) -> Result<(), GitRefusal> {
        if range
            .base()
            .is_some_and(|b| b.kind() != range.head().kind())
        {
            return Err(GitRefusal::MixedHash);
        }
        self.open()?;
        if let Some(base) = range.base() {
            self.known(base)?;
        }
        self.known(range.head())
    }
}

fn text(bytes: &[u8]) -> Result<&str, GitRefusal> {
    std::str::from_utf8(bytes).map_err(|_| GitRefusal::Oversize)
}

fn instant(field: &str) -> Result<Utc, GitRefusal> {
    let seconds: i64 = field.parse().map_err(|_| GitRefusal::Oversize)?;
    seconds
        .checked_mul(1000)
        .map(Utc::from_millis)
        .ok_or(GitRefusal::Oversize)
}

fn fact(record: &[u8]) -> Result<CommitFact, GitRefusal> {
    let fields: Vec<&str> = text(record)?.split('\u{1f}').collect();
    let [id, parents, an, ae, cn, ce, at, ct, subject] = fields[..] else {
        return Err(GitRefusal::Oversize);
    };
    let parse = |h: &str| CommitId::new(h).map_err(|_| GitRefusal::Oversize);
    let parents = parents
        .split_whitespace()
        .map(parse)
        .collect::<Result<Vec<_>, _>>()?;
    let who = |n, e| Identity::new(n, e).map_err(|_| GitRefusal::Oversize);
    Ok(CommitFact {
        id: parse(id)?,
        parents,
        author: who(an, ae)?,
        committer: who(cn, ce)?,
        authored_at: instant(at)?,
        committed_at: instant(ct)?,
        subject: Subject::new(subject).map_err(|_| GitRefusal::Oversize)?,
    })
}

/// The entries of `git diff -z --name-status -M` (or of `ls-tree -z --name-only`, all `Added`).
fn entries(bytes: &[u8], listing: bool) -> Result<Vec<ChangedPath>, GitRefusal> {
    let path = |b: &[u8]| TreePath::new(b).map_err(|_| GitRefusal::Oversize);
    let mut tokens = bytes.split(|b| *b == 0).filter(|t| !t.is_empty());
    let mut out = Vec::new();
    while let Some(first) = tokens.next() {
        if listing {
            out.push(ChangedPath {
                path: path(first)?,
                change: Change::Added,
            });
            continue;
        }
        let status = first.first().copied().ok_or(GitRefusal::Failed)?;
        let change = match status {
            b'A' | b'M' | b'T' | b'D' => {
                let p = path(tokens.next().ok_or(GitRefusal::Failed)?)?;
                let change = match status {
                    b'A' => Change::Added,
                    b'D' => Change::Deleted,
                    _ => Change::Modified,
                };
                ChangedPath { path: p, change }
            }
            b'R' | b'C' => {
                let from = path(tokens.next().ok_or(GitRefusal::Failed)?)?;
                let to = path(tokens.next().ok_or(GitRefusal::Failed)?)?;
                ChangedPath {
                    path: to,
                    change: if status == b'R' {
                        Change::Renamed { from }
                    } else {
                        Change::Added
                    },
                }
            }
            _ => return Err(GitRefusal::Failed),
        };
        out.push(change);
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

impl GitRead for LocalRepository {
    fn ancestor(&self, a: &CommitId, b: &CommitId) -> Result<Ancestry, GitRefusal> {
        if a.kind() != b.kind() {
            return Err(GitRefusal::MixedHash);
        }
        self.open()?;
        self.known(a)?;
        self.known(b)?;
        let (a, b) = (a.as_str(), b.as_str());
        let is_ancestor = match self
            .git(&["merge-base", "--is-ancestor", "--end-of-options", a, b])?
            .code
        {
            Some(0) => true,
            Some(1) => false,
            _ => return Err(GitRefusal::Failed),
        };
        let base = self.git(&["merge-base", "--end-of-options", a, b])?;
        let merge_base = if base.success {
            Some(CommitId::new(text(&base.stdout)?.trim()).map_err(|_| GitRefusal::Failed)?)
        } else {
            None
        };
        Ok(Ancestry {
            is_ancestor,
            merge_base,
        })
    }

    fn log(&self, range: &CommitRange, limit: Limit) -> Result<Vec<CommitFact>, GitRefusal> {
        self.check_range(range)?;
        let max = format!("--max-count={}", u64::from(limit.get()) + 1);
        let spec = range.base().map_or_else(
            || range.head().to_string(),
            |b| format!("{b}..{}", range.head()),
        );
        let ran = self.git(&[
            "log",
            "-z",
            "--no-mailmap",
            "--no-show-signature",
            &max,
            LOG_FORMAT,
            "--end-of-options",
            &spec,
        ])?;
        if !ran.success {
            return Err(GitRefusal::Failed);
        }
        let facts = ran
            .stdout
            .split(|b| *b == 0)
            .filter(|r| !r.is_empty())
            .map(fact)
            .collect::<Result<Vec<_>, _>>()?;
        if facts.len() > limit.get() as usize {
            return Err(GitRefusal::TooMany { limit: limit.get() });
        }
        Ok(newest_first(facts))
    }

    fn changed_paths(
        &self,
        range: &CommitRange,
        limit: Limit,
    ) -> Result<Vec<ChangedPath>, GitRefusal> {
        self.check_range(range)?;
        let head = range.head().as_str();
        let (ran, listing) = match range.base() {
            Some(base) => (
                self.git(&[
                    "diff",
                    "-z",
                    "--name-status",
                    "-M",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-color",
                    "--end-of-options",
                    base.as_str(),
                    head,
                ])?,
                false,
            ),
            None => (
                self.git(&[
                    "ls-tree",
                    "-r",
                    "-z",
                    "--name-only",
                    "--end-of-options",
                    head,
                ])?,
                true,
            ),
        };
        if !ran.success {
            return Err(GitRefusal::Failed);
        }
        let all = entries(&ran.stdout, listing)?;
        if all.len() > limit.get() as usize {
            return Err(GitRefusal::TooMany { limit: limit.get() });
        }
        Ok(all)
    }

    fn resolve(&self, r: &RefName) -> Result<CommitId, GitRefusal> {
        self.open()?;
        let spec = format!("{r}^{{commit}}");
        let ran = self.git(&[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &spec,
        ])?;
        match ran.code {
            Some(0) => CommitId::new(text(&ran.stdout)?.trim()).map_err(|_| GitRefusal::Failed),
            Some(1) => Err(GitRefusal::UnknownRef),
            _ => Err(GitRefusal::Failed),
        }
    }
}
