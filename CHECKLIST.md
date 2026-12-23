# Open work: fs-git-host-local

- [ ] 24.12. `Cargo.lock` is not committed yet: it is generated once `fs-kernel-git` 0.1.0 is in the registry (the dependency is resolved through a local patch until then, never a `[patch]` in a commit).
- [ ] 24.12. First release: tag after rows A1 + A2 and the security rows (A4 + A3); `security-list.toml` entry (C7).
- [ ] 24.12. Advisor4 G5 follow-ups: a timeout for one git call (needs a clock port, none in this head), `GIT_*` isolation row on Windows (`NUL` device, no `PATH` entry beyond git's directory), a row for a bare repository and for a worktree path.
- [ ] 24.12. gix: replace the CLI row of `ancestor`, `log`, `resolve` when MSRV 1.95 and the gix version allow it (CUT-git R3-1); `changed_paths` with renames stays CLI until gix tree diff does rename detection.
- [ ] 24.12. A commit with an empty subject makes the whole log `Oversize` (fail closed); decide with the pair whether `Subject` may be empty.
- [ ] 24.12. Advisor4 cards: K1 a wall-clock limit per git run (needs a clock/monotonic port: none in this crate); K2 a type change (`T`) stays distinct from `M` (needs a `Change::TypeChanged` variant in `fs-kernel-git`, additive, delta rows); K3 done (`GIT_NO_LAZY_FETCH=1`).
