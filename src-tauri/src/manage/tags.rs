//! Tags: listing, creating, pushing and deleting them.

use super::check_name_clash;
use crate::git::{ref_exists, run, run_str};
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub name: String,
    /// The commit it points at (annotated tags are peeled).
    pub sha: String,
    /// Tagger date for annotated tags, otherwise the commit date.
    pub time: i64,
    pub annotated: bool,
    /// The tag message's first line (annotated), or the commit's subject.
    pub subject: String,
}

/// All tags, newest first.
pub fn list_tags(repo: &Path) -> Result<Vec<Tag>, String> {
    let out = run_str(
        repo,
        &[
            "for-each-ref",
            "--sort=-creatordate",
            "--format=%(refname:short)%00%(objecttype)%00%(objectname)%00%(*objectname)%00%(creatordate:unix)%00%(contents:subject)%00%(*contents:subject)",
            "refs/tags",
        ],
    )?;
    Ok(out
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\0').collect();
            if f.len() < 7 {
                return None;
            }
            let annotated = f[1] == "tag";
            Some(Tag {
                name: f[0].to_string(),
                sha: if annotated { f[3] } else { f[2] }.to_string(),
                time: f[4].parse().unwrap_or(0),
                annotated,
                // An annotated tag without a message shows its commit's subject.
                subject: if annotated && f[5].is_empty() { f[6] } else { f[5] }.to_string(),
            })
        })
        .collect())
}

/// Check a tag name with git's own rules.
pub(super) fn check_tag_name(repo: &Path, name: &str) -> Result<(), String> {
    if name.is_empty() || name.starts_with('-') {
        return Err("enter a tag name".into());
    }
    run(repo, &["check-ref-format", &format!("refs/tags/{name}")])
        .map(|_| ())
        .map_err(|_| format!("\"{name}\" isn't a valid tag name"))
}

/// Tag `sha`: annotated when there's a message, lightweight otherwise.
pub fn create_tag(repo: &Path, name: &str, sha: &str, message: &str) -> Result<(), String> {
    check_tag_name(repo, name)?;
    check_name_clash(repo, "tag", name, None)?;
    if sha.starts_with('-') {
        return Err("invalid commit".into());
    }
    if ref_exists(repo, &format!("refs/tags/{name}")) {
        return Err(format!("a tag called {name} already exists"));
    }
    if message.trim().is_empty() {
        run(repo, &["tag", name, sha])?;
    } else {
        crate::git::run_with(repo, &["tag", "-a", name, sha, "-F", "-"], &[], Some(message.as_bytes()))?;
    }
    Ok(())
}

/// The remote tags are pushed to: origin if there is one, else the first.
pub fn tag_remote(repo: &Path) -> Result<String, String> {
    let remotes = run_str(repo, &["remote"])?;
    let list: Vec<&str> = remotes.lines().filter(|l| !l.is_empty()).collect();
    list.iter()
        .find(|r| **r == "origin")
        .or(list.first())
        .map(|r| r.to_string())
        .ok_or_else(|| "this repository has no remote".into())
}

pub fn push_tag(repo: &Path, name: &str) -> Result<String, String> {
    check_tag_name(repo, name)?;
    let remote = tag_remote(repo)?;
    run(repo, &["push", &remote, &format!("refs/tags/{name}")])?;
    Ok(remote)
}

/// Delete a tag locally, and from the remote too when asked.
pub fn delete_tag(repo: &Path, name: &str, remote_too: bool) -> Result<(), String> {
    check_tag_name(repo, name)?;
    if remote_too {
        let remote = tag_remote(repo)?;
        run(repo, &["push", &remote, "--delete", &format!("refs/tags/{name}")])?;
    }
    run(repo, &["tag", "-d", name]).map(|_| ())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagPushInfo {
    pub remote: String,
    /// Some branch on the remote already has the tagged commit.
    pub on_remote: bool,
    /// The branch checked out in this worktree, if it has the tagged commit
    /// (so pushing it first puts the commit on the remote).
    pub branch: Option<String>,
}

/// Before pushing tag `name`: is its commit on the remote yet?
pub fn tag_push_info(worktree: &Path, name: &str) -> Result<TagPushInfo, String> {
    check_tag_name(worktree, name)?;
    let remote = tag_remote(worktree)?;
    let commit =
        run_str(worktree, &["rev-parse", "--verify", &format!("refs/tags/{name}^{{commit}}")])?.trim().to_string();
    let on_remote =
        !run_str(worktree, &["for-each-ref", "--count=1", "--contains", &commit, &format!("refs/remotes/{remote}/")])?
            .trim()
            .is_empty();
    let branch = run_str(worktree, &["symbolic-ref", "--short", "-q", "HEAD"])
        .ok()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty() && run(worktree, &["merge-base", "--is-ancestor", &commit, "HEAD"]).is_ok());
    Ok(TagPushInfo { remote, on_remote, branch })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn create_list_push_delete() {
        let base = scratch_dir("tags");
        let (origin, root) = (base.join("origin.git"), base.join("work"));
        git(&base, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        init_repo(&root);
        let g = |args: &[&str]| git(&root, args);
        g(&["remote", "add", "origin", origin.to_str().unwrap()]);
        std::fs::write(root.join("a"), "1").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "first"]);
        let head = g(&["rev-parse", "HEAD"]).trim().to_string();

        create_tag(&root, "v1", &head, "").unwrap();
        create_tag(&root, "v2", &head, "Release two\n\nNotes").unwrap();
        assert!(create_tag(&root, "v1", &head, "").is_err(), "duplicate");
        assert!(create_tag(&root, "bad..name", &head, "").is_err(), "invalid");
        let tags = list_tags(&root).unwrap();
        let v1 = tags.iter().find(|t| t.name == "v1").unwrap();
        let v2 = tags.iter().find(|t| t.name == "v2").unwrap();
        assert_eq!((v1.sha.as_str(), v1.annotated, v1.subject.as_str()), (head.as_str(), false, "first"));
        assert_eq!((v2.sha.as_str(), v2.annotated, v2.subject.as_str()), (head.as_str(), true, "Release two"));

        assert_eq!(push_tag(&root, "v2").unwrap(), "origin");
        assert!(ref_exists(&origin, "refs/tags/v2"));
        delete_tag(&root, "v2", true).unwrap();
        assert!(!ref_exists(&origin, "refs/tags/v2"));
        delete_tag(&root, "v1", false).unwrap();
        assert!(list_tags(&root).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
