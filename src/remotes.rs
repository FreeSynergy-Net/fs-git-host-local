//! The reviewed remotes and the lease: where an act may go and where its ticket comes from.
//!
//! Pattern: Registry (the reviewed rows) and Port (`Lease`: a ticket per network run, from the vault door).

use fs_module_git::{ActRefusal, HostRepo};

use crate::act_command::Ticket;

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

    /// The repository a URL made by [`Self::url_of`] belongs to (the lease is asked per repository).
    pub(crate) fn repo_of(&self, url: &str) -> Option<HostRepo> {
        if let Some((known, folder)) = &self.folder {
            return (folder == url).then(|| known.clone());
        }
        let rest = url
            .strip_prefix("https://github.com/")?
            .strip_suffix(".git")?;
        let (owner, name) = rest.split_once('/')?;
        self.organisations
            .iter()
            .any(|o| o == owner)
            .then(|| HostRepo::new(owner, name).ok())
            .flatten()
    }

    /// The organisations as the comma list the credential helper reads.
    pub(crate) fn organisation_list(&self) -> String {
        self.organisations.join(",")
    }

    pub(crate) fn allows_file(&self) -> bool {
        self.folder.is_some()
    }
}

/// Where the ticket of one network run comes from: the vault door, per run and per repository. A ticket is an OPAQUE BEARER capability (it is as
/// sensitive as the credential for its lifetime: logged nowhere, in no argument); the door binds it to one repository, one redeem and a
/// short expiry; the vault turns it into the credential when the credential helper asks. This kind never holds
/// a secret.
pub trait Lease: Send + Sync {
    /// A ticket for ONE git run against `repo`.
    ///
    /// # Errors
    /// [`ActRefusal::Failed`] when there is none.
    fn ticket(&self, repo: &HostRepo) -> Result<Ticket, ActRefusal>;

    /// The git run is over (also after an error or a timeout): the ticket is ended at the vault. A ticket that is never ended expires anyway.
    fn end(&self, ticket: Ticket);
}
