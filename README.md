# fs-git-host-local

The local kind of the git read standard (`fs-kernel-git`): answers `git.read` (ancestor, log, changed paths, resolve) for a repository on
disk through the git command in a sanitized environment. It reads only, opens no network connection and runs no code of the repository.
Part of FreeSynergy; AI participation is named in the changelog. Licence: MIT OR Apache-2.0.
