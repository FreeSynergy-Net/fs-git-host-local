# Changelog

Version = tag.

## Unreleased

- Added (release train; AI-written, Claude Sonnet 5.5, c10): `Cargo.lock` from the registry `freesynergy` (`fs-module-git` 0.1.0, no path source, no `[patch]`), the library release caller, the semver signal and `.fs/release.toml` (`required = ["check"]`), every caller pinned to the current round of fs-tool-release (272552a4). Windows is not built or tested by this repo.

- Changed (name; AI-written, Claude Sonnet 5.5, c10): the contract library `fs-lib-git` became `fs-module-git` (moved from fs-lib-git@85c4658, a pure move; the crate name is the only change); this crate depends on `fs-module-git` 0.1.0 from now on, no old name and no re-export.

- Added (new crate, pre-V1 working version, only lightly tested, may change; AI-written, Claude Sonnet 5.5, c10; SECURITY class): the local kind of `fs-module-git`. `LocalRepository` answers `ancestor`, `log`, `changed_paths` and `resolve` through the git command (the CLI row of CUT-git D3; gix replaces a row when it can do it). The command runs in a sanitized environment: no system or global config, no hooks, no fsmonitor, no pager, no external diff, no textconv, no replace refs, no credential helper, every protocol off, stdin closed, output bounded to 64 MiB; every ref and id is a checked value and the arguments follow `--end-of-options`; a `.git` file (`gitdir:`) is refused; a text of the repository with a control or format character is refused (`Oversize`), never cut; a range over the limit is `TooMany`. One log order for every kind: topological, newest first, ties by committer time then id. Also (Advisor4 M1-M3): mailmap and signature display are off (`--no-mailmap`, `--no-show-signature`, `log.mailmap`, `mailmap.file`, `mailmap.blob`, `log.showSignature`, every `gpg.*.program` set to `false`); git discovery cannot walk up (`GIT_CEILING_DIRECTORIES`) and the git directory found must be `path/.git` (or `path`), checked with `rev-parse --absolute-git-dir`; a `.git` file OR link is refused; `GIT_NO_LAZY_FETCH=1`. Tests build real repositories and prove that a planted config (fsmonitor, external diff, pager, textconv, hooks) runs nothing.
