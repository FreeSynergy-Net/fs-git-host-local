//! The local kind of the git read standard (`fs-module-git`): [`LocalRepository`] answers `git.read` for a repository on disk through gix
//! (`ancestor`, `resolve`) and the git command in a sanitized environment ([`GitBinary`]) for the rest. It reads, never writes; it opens no network connection and runs no code of the
//! repository (no hook, no fsmonitor, no external diff, no textconv, no pager, no replace refs); a `.git` file is refused.
//!
//! Pattern: Strategy (a kind behind `GitRead`). Deviation: none.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

mod command;
mod local;
mod native;
mod native_log;
mod order;

pub use command::GitBinary;
pub use local::LocalRepository;
