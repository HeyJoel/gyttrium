//! A repo's own settings: its remotes, where pushes go, and the identity
//! commits are made with.

use crate::git::{run, run_str};

/// Run git for its effect, not its output.
fn exec(repo: &Path, args: &[&str]) -> Result<(), String> {
    run(repo, args).map(|_| ())
}
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    pub url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSettings {
    /// In `git remote` order.
    pub remotes: Vec<Remote>,
    /// `remote.pushDefault`: where pushes go when a branch doesn't say.
    pub push_default: Option<String>,
    /// `user.name` / `user.email` set in this repo itself.
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    /// The values from the user's global (or system) config, used when the
    /// repo doesn't set its own.
    pub inherited_name: Option<String>,
    pub inherited_email: Option<String>,
}

fn non_empty(s: String) -> Option<String> {
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// The value of `key` from the repo's own config (`.git/config`).
fn local(repo: &Path, key: &str) -> Option<String> {
    run_str(repo, &["config", "--local", "--get", key]).ok().and_then(non_empty)
}

/// The value of `key` from any config but the repo's own: the last one git
/// reads, as git would use it, following includes.
fn inherited(repo: &Path, key: &str) -> Option<String> {
    let out = run_str(repo, &["config", "--show-scope", "--get-all", key]).unwrap_or_default();
    out.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(scope, _)| *scope != "local" && *scope != "worktree")
        .last()
        .and_then(|(_, v)| non_empty(v.to_string()))
}

fn remote_names(repo: &Path) -> Vec<String> {
    run_str(repo, &["remote"]).unwrap_or_default().lines().filter_map(|l| non_empty(l.to_string())).collect()
}

pub fn repo_settings(repo: &Path) -> Result<RepoSettings, String> {
    let remotes = remote_names(repo)
        .into_iter()
        .map(|name| {
            let url = run_str(repo, &["remote", "get-url", "--", &name]).ok().and_then(non_empty).unwrap_or_default();
            Remote { name, url }
        })
        .collect();
    Ok(RepoSettings {
        remotes,
        push_default: local(repo, "remote.pushDefault"),
        user_name: local(repo, "user.name"),
        user_email: local(repo, "user.email"),
        inherited_name: inherited(repo, "user.name"),
        inherited_email: inherited(repo, "user.email"),
    })
}

/// Check a new remote's name: git's own rules (it becomes part of
/// `refs/remotes/<name>/…`), and not one the repo already has.
fn check_remote_name(repo: &Path, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Give the remote a name.".into());
    }
    if name.starts_with('-') || name.contains('/') || name.chars().any(char::is_whitespace) {
        return Err(format!("“{name}” isn't a valid remote name."));
    }
    exec(repo, &["check-ref-format", &format!("refs/remotes/{name}/x")])
        .map_err(|_| format!("“{name}” isn't a valid remote name."))?;
    if remote_names(repo).iter().any(|r| r.eq_ignore_ascii_case(name)) {
        return Err(format!("There's already a remote called “{name}”."));
    }
    Ok(())
}

fn check_url(url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err("Give the remote's URL.".into());
    }
    if url.starts_with('-') || url.chars().any(char::is_whitespace) {
        return Err(format!("“{url}” isn't a valid URL."));
    }
    Ok(())
}

fn check_existing(repo: &Path, name: &str) -> Result<(), String> {
    if name.starts_with('-') || !remote_names(repo).iter().any(|r| r == name) {
        return Err(format!("There's no remote called {name}"));
    }
    Ok(())
}

pub fn add_remote(repo: &Path, name: &str, url: &str) -> Result<(), String> {
    let (name, url) = (name.trim(), url.trim());
    check_remote_name(repo, name)?;
    check_url(url)?;
    exec(repo, &["remote", "add", name, url])
}

/// Rename a remote. Git moves its remote-tracking branches and updates the
/// branches that track it.
pub fn rename_remote(repo: &Path, old: &str, new: &str) -> Result<(), String> {
    let new = new.trim();
    check_existing(repo, old)?;
    if new == old {
        return Ok(());
    }
    // A change of capitals only is allowed: the clash is with itself.
    if !new.eq_ignore_ascii_case(old) {
        check_remote_name(repo, new)?;
    }
    let push_default = local(repo, "remote.pushDefault");
    exec(repo, &["remote", "rename", old, new])?;
    // Older gits leave remote.pushDefault pointing at the old name.
    if push_default.as_deref() == Some(old) {
        exec(repo, &["config", "remote.pushDefault", new])?;
    }
    Ok(())
}

pub fn set_remote_url(repo: &Path, name: &str, url: &str) -> Result<(), String> {
    let url = url.trim();
    check_existing(repo, name)?;
    check_url(url)?;
    exec(repo, &["remote", "set-url", name, url])
}

/// Remove a remote, its remote-tracking branches, and the upstream setting
/// of branches that tracked it.
pub fn remove_remote(repo: &Path, name: &str) -> Result<(), String> {
    check_existing(repo, name)?;
    exec(repo, &["remote", "remove", name])?;
    if local(repo, "remote.pushDefault").as_deref() == Some(name) {
        unset(repo, "remote.pushDefault")?;
    }
    Ok(())
}

/// Remove `key` from the repo's own config; fine if it wasn't set.
fn unset(repo: &Path, key: &str) -> Result<(), String> {
    if local(repo, key).is_none() {
        return Ok(());
    }
    exec(repo, &["config", "--local", "--unset-all", key])
}

/// Where pushes go when a branch doesn't say (None = the branch's upstream).
pub fn set_push_default(repo: &Path, remote: Option<&str>) -> Result<(), String> {
    match remote {
        Some(r) => {
            check_existing(repo, r)?;
            exec(repo, &["config", "--local", "remote.pushDefault", r])
        }
        None => unset(repo, "remote.pushDefault"),
    }
}

/// Set this repo's own `user.name` and `user.email`; empty or None goes
/// back to the global value.
pub fn set_identity(repo: &Path, name: Option<&str>, email: Option<&str>) -> Result<(), String> {
    for (key, value) in [("user.name", name), ("user.email", email)] {
        match value.map(str::trim).filter(|v| !v.is_empty()) {
            Some(v) => exec(repo, &["config", "--local", key, v])?,
            None => unset(repo, key)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    #[test]
    fn remotes_and_push_default() {
        let root = scratch_dir("settings-remotes");
        let origin = root.join("origin.git");
        git(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);

        add_remote(&repo, "origin", origin.to_str().unwrap()).unwrap();
        g(&["push", "-q", "-u", "origin", "main"]);
        add_remote(&repo, "fork", "https://example.com/me/fork.git").unwrap();
        let s = repo_settings(&repo).unwrap();
        let names: Vec<_> = s.remotes.iter().map(|r| (r.name.as_str(), r.url.as_str())).collect();
        assert_eq!(names, [("fork", "https://example.com/me/fork.git"), ("origin", origin.to_str().unwrap())]);

        // Bad names and URLs, and duplicates (whatever the capitals).
        assert!(add_remote(&repo, "Origin", "x").unwrap_err().contains("already"));
        assert!(add_remote(&repo, "-x", "x").is_err());
        assert!(add_remote(&repo, "a/b", "x").is_err());
        assert!(add_remote(&repo, "a..b", "x").is_err());
        assert!(add_remote(&repo, "ok", "--upload-pack=x").is_err());
        assert!(add_remote(&repo, "ok", "").is_err());

        set_remote_url(&repo, "fork", "https://example.com/me/other.git").unwrap();
        assert_eq!(g(&["remote", "get-url", "fork"]).trim(), "https://example.com/me/other.git");
        assert!(set_remote_url(&repo, "nope", "x").is_err());

        set_push_default(&repo, Some("fork")).unwrap();
        assert_eq!(repo_settings(&repo).unwrap().push_default.as_deref(), Some("fork"));
        assert!(set_push_default(&repo, Some("nope")).is_err());

        // Renaming keeps pushDefault and tracking pointed at it.
        rename_remote(&repo, "fork", "mine").unwrap();
        assert_eq!(repo_settings(&repo).unwrap().push_default.as_deref(), Some("mine"));
        rename_remote(&repo, "origin", "upstream").unwrap();
        assert_eq!(g(&["rev-parse", "--abbrev-ref", "main@{upstream}"]).trim(), "upstream/main");
        assert!(rename_remote(&repo, "mine", "upstream").is_err());

        // Removing unsets pushDefault when it was that remote.
        remove_remote(&repo, "mine").unwrap();
        let s = repo_settings(&repo).unwrap();
        assert_eq!(s.push_default, None);
        assert_eq!(s.remotes.len(), 1);
        set_push_default(&repo, None).unwrap(); // already unset: fine
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn identity() {
        let root = scratch_dir("settings-identity");
        init_repo(&root);
        set_identity(&root, Some(" Ada "), Some("ada@example.com")).unwrap();
        let s = repo_settings(&root).unwrap();
        assert_eq!((s.user_name.as_deref(), s.user_email.as_deref()), (Some("Ada"), Some("ada@example.com")));
        set_identity(&root, None, Some("")).unwrap();
        let s = repo_settings(&root).unwrap();
        assert_eq!((s.user_name, s.user_email), (None, None));
        set_identity(&root, None, None).unwrap(); // nothing to unset: fine
        let _ = std::fs::remove_dir_all(&root);
    }
}
