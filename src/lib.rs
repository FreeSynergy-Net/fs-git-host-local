//! The local kind of the git read standard (`fs-module-git`): [`LocalRepository`] answers `git.read` for a repository on disk through the
//! git command in a sanitized environment ([`GitBinary`]). It reads, never writes; it opens no network connection and runs no code of the
//! repository (no hook, no fsmonitor, no external diff, no textconv, no pager, no replace refs); a `.git` file is refused.
//!
//! Pattern: Strategy (a kind behind `GitRead`). Deviation: none.

#![deny(missing_docs)]
#![warn(clippy::pedantic)]

mod act_command;
mod act_config;
mod act_report;
mod act_values;
mod acts;
#[cfg(feature = "kit")]
mod acts_kit;
mod command;
mod local;
mod order;
mod remotes;

pub use act_values::{Helper, Ticket};
pub use acts::LocalActs;
pub use command::GitBinary;
pub use local::LocalRepository;
pub use remotes::{Lease, Remotes};
