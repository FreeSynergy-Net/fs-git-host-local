//! The rig of the act rows: a working repository, a bare folder as the remote, the acts of the kind, a fake lease.
//!
//! Pattern: Test fixture.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use fs_git_host_local::{Helper, Lease, LocalActs, Remotes, Token};
use fs_module_git::{
    ActRefusal, CommitId, HostRepo, Identity, RefName, RepoPath, Subject, TagRequest,
    UnreviewedBranch,
};

use super::{base, fresh, git, git_binary};

pub const SECRET: &str = "faketoken0123456789";

pub struct Fake;

impl Lease for Fake {
    fn token(&self) -> Result<Token, ActRefusal> {
        Token::new(SECRET)
    }
}

pub struct Rig {
    pub work: PathBuf,
    pub bare: PathBuf,
    pub acts: LocalActs,
    pub to: HostRepo,
}

pub fn rig(name: &str) -> Rig {
    let work = fresh(name);
    let bare = base().join(format!("{name}-remote.git"));
    let _ = fs::remove_dir_all(&bare);
    fs::create_dir_all(&bare).expect("mkdir");
    git(&bare, &["init", "-q", "--bare", "-b", "main"]);
    let helper_file = base().join("helper.sh");
    fs::write(&helper_file, "#!/bin/sh\nexit 0\n").expect("helper");
    let to = HostRepo::new("FreeSynergy-Net", "rows").expect("repo");
    let acts = LocalActs::new(
        RepoPath::new(&work).expect("path"),
        git_binary(),
        Remotes::folder_for_rows(to.clone(), &bare),
        Helper::at(helper_file).expect("helper"),
        Box::new(Fake),
    );
    Rig {
        work,
        bare,
        acts,
        to,
    }
}

pub fn full(text: &str) -> RefName {
    RefName::full(text).expect("ref")
}

pub fn draft(name: &str) -> UnreviewedBranch {
    UnreviewedBranch::new(full(&format!("refs/heads/unreviewed/{name}"))).expect("draft")
}

pub fn remote_head(bare: &Path, reference: &str) -> Option<String> {
    let out = std::process::Command::new("git")
        .current_dir(bare)
        .args(["rev-parse", "-q", "--verify", reference])
        .output()
        .expect("git");
    out.status.success().then(|| {
        String::from_utf8(out.stdout)
            .expect("utf8")
            .trim()
            .to_owned()
    })
}

pub fn tag_request(name: &str, commit: &CommitId) -> TagRequest {
    TagRequest::new(
        full(&format!("refs/tags/{name}")),
        commit.clone(),
        Subject::new("release").expect("subject"),
        Identity::new("FreeSynergy", "support@freesynergy.net").expect("who"),
    )
    .expect("tag request")
}
