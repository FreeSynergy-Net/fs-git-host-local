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
        // git hands the value to a shell, which reads a backslash as an escape: on Windows the path is given with `/` (a drive letter
        // `X:` only at the start)
        let value = if cfg!(windows) {
            text.replace('\\', "/")
        } else {
            text.to_owned()
        };
        let plain = value.bytes().enumerate().all(|(n, b)| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'/' | b'-' | b'_' | b'.')
                || (cfg!(windows) && n == 1 && b == b':')
        });
        // a UNC path (`//server/share`) is no local file
        if path.is_absolute() && plain && !value.starts_with("//") && path.is_file() {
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
