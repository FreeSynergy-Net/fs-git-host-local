# Changelog

Version = tag.

## Unreleased

- Added (new crate, pre-V1 working version, only lightly tested, may change; AI-written, Claude Sonnet 5.5, c10; SECURITY class): the local kind of `fs-kernel-git`. `LocalRepository` answers `ancestor`, `log`, `changed_paths` and `resolve` through the git command (the CLI row of CUT-git D3; gix replaces a row when it can do it). The command runs in a sanitized environment: no system or global config, no hooks, no fsmonitor, no pager, no external diff, no textconv, no replace refs, no credential helper, every protocol off, stdin closed, output bounded to 64 MiB; every ref and id is a checked value and the arguments follow `--end-of-options`; a `.git` file (`gitdir:`) is refused; a text of the repository with a control or format character is refused (`Oversize`), never cut; a range over the limit is `TooMany`. One log order for every kind: topological, newest first, ties by committer time then id. Tests build real repositories and prove that a planted config (fsmonitor, external diff, pager, textconv, hooks) runs nothing.
