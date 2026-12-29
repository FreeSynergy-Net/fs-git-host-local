//! The reviewed remotes and the lease: where an act may go and where its token comes from.
//!
//! Pattern: Registry (the reviewed rows) and Port (`Lease`, taken per call from the vault door).

use fs_module_git::{ActRefusal, HostRepo};

use crate::act_command::Token;

/// The organisations whose repositories an act may reach: the URL is built here from a checked `HostRepo`, so it is always
/// `https://github.com/<organisation>/<name>.git` (no userinfo, no port, no other host); any other owner is `ForeignRemote`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remotes {
    organisations: Vec<String>,
    folder: Option<(HostRepo, String)>,
}

impl Remotes {
    /// The remotes of these organisations.
    #[must_use]
    pub fn organisations(names: &[&str]) -> Self {
        Self {
            organisations: names.iter().map(|n| (*n).to_owned()).collect(),
            folder: None,
        }
    }

    /// Rows only: one plain folder (a bare repository) as the remote of `repo`.
    #[cfg(feature = "kit")]
    #[must_use]
    pub fn folder_for_rows(repo: HostRepo, folder: &std::path::Path) -> Self {
        Self {
            organisations: Vec::new(),
            folder: Some((repo, folder.display().to_string())),
        }
    }

    /// The URL of `repo`.
    ///
    /// # Errors
    /// [`ActRefusal::ForeignRemote`] when the owner is not one of the organisations.
    pub(crate) fn url_of(&self, repo: &HostRepo) -> Result<String, ActRefusal> {
        if let Some((known, folder)) = &self.folder {
            return if known == repo {
                Ok(folder.clone())
            } else {
                Err(ActRefusal::ForeignRemote)
            };
        }
        if self.organisations.iter().any(|o| o == repo.owner()) {
            Ok(format!(
                "https://github.com/{}/{}.git",
                repo.owner(),
                repo.name()
            ))
        } else {
            Err(ActRefusal::ForeignRemote)
        }
    }

    /// The organisations as the comma list the credential helper reads.
    pub(crate) fn organisation_list(&self) -> String {
        self.organisations.join(",")
    }

    pub(crate) fn allows_file(&self) -> bool {
        self.folder.is_some()
    }
}

/// Where the token of one act comes from (a lease of the vault door, taken per call; the kind keeps none).
pub trait Lease: Send + Sync {
    /// The token for this call.
    ///
    /// # Errors
    /// [`ActRefusal::Failed`] when there is none.
    fn token(&self) -> Result<Token, ActRefusal>;
}
