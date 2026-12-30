//! The two small values of a network act: the one credential helper program and the ticket of one run.
//!
//! Pattern: Value objects (checked at the constructor).

use std::fmt;
use std::path::PathBuf;

use fs_module_git::ActRefusal;

use crate::act_command::MAX_TOKEN_BYTES;

/// The one credential helper program: an absolute path of plain characters to a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Helper(pub(crate) PathBuf);

impl Helper {
    /// The path comes from reviewed data only (a program of ours, checked like the git binary once that check exists).
    ///
    /// # Errors
    /// [`ActRefusal::Failed`] when the path is not absolute, not an existing file, or holds a character other than letters, digits,
    /// `/`, `-`, `_`, `.` (git would hand the text to a shell); on Windows `\\` is read as `/` and a drive letter `X:` is allowed.
    pub fn at(path: PathBuf) -> Result<Self, ActRefusal> {
        let text = path.to_str().ok_or(ActRefusal::Failed)?;
        if path.is_absolute() && plain_helper(text, cfg!(windows)) && path.is_file() {
            Ok(Self(path))
        } else {
            Err(ActRefusal::Failed)
        }
    }

    /// The value of `credential.helper`: the path as git's shell reads it (`/` separators on Windows).
    pub(crate) fn config_value(&self) -> String {
        let text = self.0.to_string_lossy();
        if cfg!(windows) {
            text.replace('\\', "/")
        } else {
            text.into_owned()
        }
    }
}

/// A ticket from a lease: letters, digits, `_` and `-` only, at most 256 bytes; its `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct Ticket(pub(crate) String);

impl Ticket {
    /// # Errors
    /// [`ActRefusal::Failed`] for an empty, long or odd token.
    pub fn new(text: &str) -> Result<Self, ActRefusal> {
        let plain = text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
        if text.is_empty() || text.len() > MAX_TOKEN_BYTES || !plain {
            return Err(ActRefusal::Failed);
        }
        Ok(Self(text.to_owned()))
    }
}

impl fmt::Debug for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ticket(..)")
    }
}

/// Is `text` a helper path of plain characters? On Windows (`windows`) a backslash is read as `/` (git hands the value to a shell) and a
/// drive letter `X:` is allowed at the start; a path that starts with `//` (a UNC share) is no local file and is refused.
fn plain_helper(text: &str, windows: bool) -> bool {
    let value = if windows {
        text.replace('\\', "/")
    } else {
        text.to_owned()
    };
    !value.starts_with("//")
        && value.bytes().enumerate().all(|(n, b)| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'/' | b'-' | b'_' | b'.')
                || (windows && n == 1 && b == b':')
        })
}

#[cfg(test)]
mod tests {
    use super::plain_helper;

    #[test]
    fn plain_paths_pass_and_a_share_a_blank_or_a_shell_character_is_refused() {
        assert!(plain_helper("/opt/fs/helper", false));
        assert!(plain_helper("C:\\work\\helper.exe", true));
        assert!(plain_helper("C:/work/helper.exe", true));
        for bad in ["//server/share/x", "/a b/x", "/a;b", "/a$b", "/a'b"] {
            assert!(!plain_helper(bad, false), "{bad}");
        }
        assert!(!plain_helper("\\\\server\\share\\x.exe", true));
        // a drive letter is a Windows thing only
        assert!(!plain_helper("C:/work/helper", false));
    }
}
