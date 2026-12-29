//! The repository's own configuration, read as text BEFORE an act: a setting that could change where the push goes, how it
//! authenticates or what runs makes the act refuse (`UnsafeConfig`). The reader is deliberately crude and conservative: it looks only at
//! section names and key names, and any section or key it cannot tell apart from a listed one is treated as listed.
//!
//! Pattern: Specification (a pure predicate over the text, rows without a repository).

use fs_module_git::ActRefusal;

/// Sections that are refused whole.
const REFUSED_SECTIONS: [&str; 6] = ["url", "http", "credential", "push", "include", "includeif"];
/// Keys refused in the section `remote`.
const REFUSED_REMOTE_KEYS: [&str; 4] = ["pushurl", "receivepack", "uploadpack", "proxy"];

/// The repository's own configuration holds nothing an act refuses, and `.git` is a folder (not a file or a link). The git folder
/// must also have no `commondir` (a shared configuration elsewhere), no `config.worktree` (a second configuration) and no
/// `objects/info/alternates` (objects and a command from elsewhere).
pub(crate) fn check_git_dir(root: &std::path::Path) -> Result<(), ActRefusal> {
    let dot_git = root.join(".git");
    let git_dir = if std::fs::symlink_metadata(&dot_git).is_ok_and(|m| m.is_dir()) {
        dot_git
    } else if std::fs::symlink_metadata(&dot_git).is_ok() {
        return Err(ActRefusal::Failed);
    } else {
        root.to_path_buf()
    };
    for extra in ["commondir", "config.worktree", "objects/info/alternates"] {
        if std::fs::symlink_metadata(git_dir.join(extra)).is_ok() {
            return Err(ActRefusal::UnsafeConfig);
        }
    }
    let text = std::fs::read(git_dir.join("config")).map_err(|_| ActRefusal::Failed)?;
    if is_safe(&text) {
        Ok(())
    } else {
        Err(ActRefusal::UnsafeConfig)
    }
}

/// `true` when the configuration text holds nothing an act refuses.
pub(crate) fn is_safe(config: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(config) else {
        return false;
    };
    let mut section = String::new();
    for raw in text.lines() {
        let mut line = raw.trim();
        if let Some(rest) = line.strip_prefix('[') {
            let Some(end) = rest.find(']') else {
                return false;
            };
            section = section_name(&rest[..end]);
            if REFUSED_SECTIONS.contains(&section.as_str()) {
                return false;
            }
            line = rest[end + 1..].trim();
        }
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        let key = line
            .split(['=', ' ', '\t'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let refused = match section.as_str() {
            "remote" => REFUSED_REMOTE_KEYS.contains(&key.as_str()),
            "core" => matches!(
                key.as_str(),
                "sshcommand" | "alternaterefscommand" | "alternaterefsprefixes"
            ),
            _ => false,
        };
        if refused {
            return false;
        }
    }
    true
}

/// `core`, `remote "origin"`, `url "x"` -> the lower-case name of the section.
fn section_name(header: &str) -> String {
    header
        .trim()
        .split(['"', ' ', '\t', '.'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::is_safe;

    #[test]
    fn a_plain_configuration_is_safe() {
        assert!(is_safe(b"[core]\n\trepositoryformatversion = 0\n\tbare = false\n[remote \"origin\"]\n\turl = https://github.com/a/b.git\n"));
    }

    #[test]
    fn every_listed_setting_is_refused() {
        for bad in [
            "[url \"https://evil/\"]\n\tinsteadOf = https://github.com/\n",
            "[url \"https://evil/\"]\n\tpushInsteadOf = https://github.com/\n",
            "[remote \"origin\"]\n\tpushurl = https://evil/x.git\n",
            "[remote \"origin\"]\n\tPROXY = http://evil\n",
            "[remote \"origin\"]\n\treceivepack = evil\n",
            "[remote \"origin\"]\n\tuploadpack = evil\n",
            "[http]\n\tsslVerify = false\n",
            "[http \"https://github.com/\"]\n\textraHeader = x\n",
            "[credential]\n\thelper = evil\n",
            "[push]\n\tfollowTags = true\n",
            "[core]\n\tsshCommand = evil\n",
            "[core]\n\tSshCommand=evil\n",
            "[core]\n\talternateRefsCommand = evil\n",
            "[core]\n\tAlternateRefsPrefixes = x\n",
            "[include]\n\tpath = /x\n",
            "[includeIf \"gitdir:/\"]\n\tpath = /x\n",
            "[core] sshCommand = evil\n",
            "[url.\"https://evil/\"]\n\tinsteadOf = x\n",
            "[core\n",
        ] {
            assert!(!is_safe(bad.as_bytes()), "{bad:?}");
        }
        assert!(!is_safe(&[0xff, 0xfe]));
    }
}
