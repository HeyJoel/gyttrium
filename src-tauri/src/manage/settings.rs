//! A repo's own settings: its remotes, where pushes go, and the identity
//! commits are made with.

use crate::forge;
use crate::git::{run, run_str};
use crate::review;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

/// Run git for its effect, not its output.
fn exec(repo: &Path, args: &[&str]) -> Result<(), String> {
    run(repo, args).map(|_| ())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    pub url: String,
    /// The kind of web site, when set by hand (`forge::KINDS`, or "none").
    pub web: Option<String>,
    /// The kind worked out from the URL, or None if it has no web page.
    pub detected_web: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSettings {
    /// In `git remote` order.
    pub remotes: Vec<Remote>,
    /// `remote.pushDefault`: where branches are pushed (None = where they pull from).
    pub push_default: Option<String>,
    /// `user.name` / `user.email` set in this repo itself.
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    /// The values from the user's global (or system) config, used when the
    /// repo doesn't set its own.
    pub inherited_name: Option<String>,
    pub inherited_email: Option<String>,
    /// The remote whose pull request comments are shown (`review::REMOTE_KEY`); None when off.
    pub review_remote: Option<String>,
    /// For each kind of site, why its pull request comments can't be shown, or None if they can.
    pub review_support: std::collections::BTreeMap<String, Option<String>>,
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

/// The repo's remotes' names.
pub fn remote_names(repo: &Path) -> Vec<String> {
    run_str(repo, &["remote"]).unwrap_or_default().lines().filter_map(|l| non_empty(l.to_string())).collect()
}

pub fn repo_settings(repo: &Path) -> Result<RepoSettings, String> {
    let remotes = remote_names(repo)
        .into_iter()
        .map(|name| {
            let url = run_str(repo, &["remote", "get-url", "--", &name]).ok().and_then(non_empty).unwrap_or_default();
            let web = local(repo, &forge::kind_key(&name)).map(|k| k.to_ascii_lowercase());
            let detected_web = forge::detected_kind(&url);
            Remote { name, url, web, detected_web }
        })
        .collect();
    Ok(RepoSettings {
        remotes,
        push_default: local(repo, "remote.pushDefault"),
        user_name: local(repo, "user.name"),
        user_email: local(repo, "user.email"),
        inherited_name: inherited(repo, "user.name"),
        inherited_email: inherited(repo, "user.email"),
        review_remote: local(repo, review::REMOTE_KEY),
        review_support: review::support(),
    })
}

/// A remote as the dialog left it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEdit {
    /// Its name before the edit; None for a new remote.
    pub original: Option<String>,
    pub name: String,
    pub url: String,
    pub removed: bool,
    /// The kind of web site chosen (None = worked out from the URL).
    #[serde(default)]
    pub web: Option<String>,
}

/// Everything the Repository settings dialog saves at once.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsEdit {
    pub remotes: Vec<RemoteEdit>,
    pub push_default: Option<String>,
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    /// The remote whose pull request comments to show (its new name); None for off.
    #[serde(default)]
    pub review_remote: Option<String>,
}

fn check_name_format(repo: &Path, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Every remote needs a name.".into());
    }
    let bad = name.starts_with('-') || name.contains('/') || name.chars().any(char::is_whitespace);
    if bad || exec(repo, &["check-ref-format", &format!("refs/remotes/{name}/x")]).is_err() {
        return Err(format!("“{name}” isn't a valid remote name."));
    }
    Ok(())
}

fn check_url(name: &str, url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err(format!("Give a URL for {name}."));
    }
    if url.starts_with('-') || url.chars().any(char::is_whitespace) {
        return Err(format!("“{url}” isn't a valid URL."));
    }
    Ok(())
}

fn trimmed(v: &Option<String>) -> Option<String> {
    v.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string)
}

/// Save the dialog's changes. Git can't apply them as one transaction, so
/// everything is checked first (names, URLs, clashes, the push remote) and
/// only then applied, in an order where each step can't trip on the next:
/// removes, renames, URLs, adds, then the push remote and identity. If git
/// still fails partway (say its config is locked), the error says which
/// changes were already saved. Returns the names of added remotes, to fetch.
pub fn save_settings(repo: &Path, edit: &SettingsEdit) -> Result<Vec<String>, String> {
    let current = repo_settings(repo)?;
    let url_of = |name: &str| current.remotes.iter().find(|r| r.name == name).map(|r| r.url.as_str());

    // --- check ---
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    for r in &edit.remotes {
        if let Some(o) = &r.original
            && url_of(o).is_none()
        {
            return Err(format!("The remote {o} no longer exists. Close the dialog and open it again."));
        }
        if r.removed {
            continue;
        }
        let (name, url) = (r.name.trim(), r.url.trim());
        // Only names being given now are checked: git allows some this dialog
        // doesn't offer (such as `team/upstream`), and an existing one mustn't
        // stop the other settings from saving.
        if r.original.as_deref() != Some(name) {
            check_name_format(repo, name)?;
        }
        check_url(name, url)?;
        if !seen.insert(name.to_lowercase()) {
            return Err(format!("There are two remotes called “{name}”."));
        }
        if let Some(k) = &r.web
            && k != "none"
            && !forge::KINDS.contains(&k.as_str())
        {
            return Err(format!("“{k}” isn't a kind of site."));
        }
        kept.push((r.original.as_deref(), name, url));
    }
    let push_default = trimmed(&edit.push_default);
    if let Some(p) = &push_default
        && !kept.iter().any(|(_, n, _)| n == p)
    {
        return Err(format!("The push remote {p} isn't one of the remotes."));
    }
    let review_remote = trimmed(&edit.review_remote);
    if let Some(r) = &review_remote
        && !kept.iter().any(|(_, n, _)| n == r)
    {
        return Err(format!("The remote for pull request comments, {r}, isn't one of the remotes."));
    }

    // --- apply ---
    let mut done = 0;
    let mut step =
        |result: Result<(), String>| -> Result<(), String> {
            result.map_err(|e| {
                if done == 0 { e } else { format!("Some changes were saved, but the rest weren't: {e}") }
            })?;
            done += 1;
            Ok(())
        };
    for r in edit.remotes.iter().filter(|r| r.removed) {
        if let Some(o) = &r.original {
            step(exec(repo, &["remote", "remove", o]))?;
        }
    }
    // Renames go through a temporary name when the new name is taken by a
    // remote that's itself being renamed (a swap), or differs only in
    // capitals (which case-insensitive file systems see as the same).
    let renames: Vec<(&str, &str)> =
        kept.iter().filter_map(|(o, n, _)| o.filter(|o| o != n).map(|o| (o, *n))).collect();
    let mut staged = Vec::new();
    for (i, (old, new)) in renames.iter().enumerate() {
        let taken = current.remotes.iter().any(|r| r.name.eq_ignore_ascii_case(new));
        if taken {
            let tmp = format!("gyttrium-rename-{i}");
            step(exec(repo, &["remote", "rename", old, &tmp]))?;
            staged.push((tmp, *new));
        } else {
            step(exec(repo, &["remote", "rename", old, new]))?;
        }
    }
    for (tmp, new) in &staged {
        step(exec(repo, &["remote", "rename", tmp, new]))?;
    }
    for (o, name, url) in &kept {
        if let Some(o) = o
            && url_of(o) != Some(*url)
        {
            step(exec(repo, &["remote", "set-url", name, url]))?;
        }
    }
    let mut added = Vec::new();
    for (o, name, url) in &kept {
        if o.is_none() {
            step(exec(repo, &["remote", "add", name, url]))?;
            added.push(name.to_string());
        }
    }
    // Web links: git renamed the setting along with its remote, so compare by the new name.
    for r in edit.remotes.iter().filter(|r| !r.removed) {
        let key = forge::kind_key(r.name.trim());
        let want = trimmed(&r.web);
        if local(repo, &key).map(|k| k.to_ascii_lowercase()) != want {
            step(match &want {
                Some(k) => exec(repo, &["config", "--local", &key, k]),
                None => unset(repo, &key),
            })?;
        }
    }
    // Git may have unset or renamed it along with a remote; set it as chosen.
    if local(repo, "remote.pushDefault") != push_default {
        step(match &push_default {
            Some(p) => exec(repo, &["config", "--local", "remote.pushDefault", p]),
            None => unset(repo, "remote.pushDefault"),
        })?;
    }
    // Git doesn't rename or remove this along with its remote, so it's always set as chosen.
    if local(repo, review::REMOTE_KEY) != review_remote {
        step(match &review_remote {
            Some(r) => exec(repo, &["config", "--local", review::REMOTE_KEY, r]),
            None => unset(repo, review::REMOTE_KEY),
        })?;
    }
    for (key, value, now) in [
        ("user.name", trimmed(&edit.user_name), &current.user_name),
        ("user.email", trimmed(&edit.user_email), &current.user_email),
    ] {
        if value != *now {
            step(match &value {
                Some(v) => exec(repo, &["config", "--local", key, v]),
                None => unset(repo, key),
            })?;
        }
    }
    Ok(added)
}

/// Remove `key` from the repo's own config; fine if it wasn't set.
fn unset(repo: &Path, key: &str) -> Result<(), String> {
    if local(repo, key).is_none() {
        return Ok(());
    }
    exec(repo, &["config", "--local", "--unset-all", key])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{git, init_repo, scratch_dir};

    fn edit(remotes: &[(Option<&str>, &str, &str, bool)], push: Option<&str>) -> SettingsEdit {
        SettingsEdit {
            remotes: remotes
                .iter()
                .map(|(o, n, u, removed)| RemoteEdit {
                    original: o.map(str::to_string),
                    name: n.to_string(),
                    url: u.to_string(),
                    removed: *removed,
                    web: None,
                })
                .collect(),
            push_default: push.map(str::to_string),
            user_name: None,
            user_email: None,
            review_remote: None,
        }
    }
    fn remotes(repo: &Path) -> Vec<(String, String)> {
        repo_settings(repo).unwrap().remotes.into_iter().map(|r| (r.name, r.url)).collect()
    }

    #[test]
    fn remotes_and_push_remote() {
        let root = scratch_dir("settings-remotes");
        let origin = root.join("origin.git");
        git(&root, &["init", "-q", "--bare", origin.to_str().unwrap()]);
        let o = origin.to_str().unwrap();
        let repo = root.join("repo");
        init_repo(&repo);
        let g = |args: &[&str]| git(&repo, args);
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);

        // Add two remotes and choose where to push, in one save.
        let added =
            save_settings(&repo, &edit(&[(None, "origin", o, false), (None, "fork", "u:fork", false)], Some("fork")))
                .unwrap();
        assert_eq!(added, ["origin", "fork"]);
        assert_eq!(repo_settings(&repo).unwrap().push_default.as_deref(), Some("fork"));
        g(&["push", "-q", "-u", "origin", "main"]);

        // Nothing is applied when any of it is wrong.
        let bad = [
            edit(&[(Some("origin"), "origin", o, false), (Some("fork"), "Origin", "u:fork", false)], None),
            edit(&[(Some("origin"), "-x", o, false), (Some("fork"), "fork", "u:fork", false)], None),
            edit(&[(Some("origin"), "a..b", o, false), (Some("fork"), "fork", "u:fork", false)], None),
            edit(&[(Some("origin"), "origin", "--upload-pack=x", false), (Some("fork"), "fork", "u:2", false)], None),
            edit(&[(Some("origin"), "origin", o, false), (Some("fork"), "fork", "u:fork", true)], Some("fork")),
            edit(&[(Some("gone"), "gone", "u", false)], None),
        ];
        for e in &bad {
            assert!(save_settings(&repo, e).is_err());
        }
        assert_eq!(remotes(&repo), [("fork".into(), "u:fork".into()), ("origin".into(), o.into())]);

        // A swap of names, a new URL, and pushing where you pull.
        save_settings(
            &repo,
            &edit(&[(Some("origin"), "fork", o, false), (Some("fork"), "origin", "u:new", false)], None),
        )
        .unwrap();
        assert_eq!(remotes(&repo), [("fork".into(), o.into()), ("origin".into(), "u:new".into())]);
        assert_eq!(g(&["rev-parse", "--abbrev-ref", "main@{upstream}"]).trim(), "fork/main");
        assert_eq!(repo_settings(&repo).unwrap().push_default, None);

        // A change of capitals only, and a remove.
        save_settings(
            &repo,
            &edit(&[(Some("fork"), "Fork", o, false), (Some("origin"), "origin", "u:new", true)], Some("Fork")),
        )
        .unwrap();
        assert_eq!(remotes(&repo), [("Fork".into(), o.into())]);
        assert_eq!(repo_settings(&repo).unwrap().push_default.as_deref(), Some("Fork"));

        // A kind of web site, kept through a rename, and cleared again.
        let mut e = edit(&[(Some("Fork"), "Fork", o, false)], None);
        e.remotes[0].web = Some("gitlab".into());
        save_settings(&repo, &e).unwrap();
        let mut e = edit(&[(Some("Fork"), "up", o, false)], None);
        e.remotes[0].web = Some("gitlab".into());
        save_settings(&repo, &e).unwrap();
        let r = &repo_settings(&repo).unwrap().remotes[0];
        assert_eq!((r.name.as_str(), r.web.as_deref(), r.detected_web.as_deref()), ("up", Some("gitlab"), None));
        e.remotes[0].web = Some("nonsense".into());
        assert!(save_settings(&repo, &e).is_err());
        save_settings(&repo, &edit(&[(Some("up"), "up", o, false)], None)).unwrap();
        assert_eq!(repo_settings(&repo).unwrap().remotes[0].web, None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The remote for pull request comments follows a rename (the dialog sends the new name) and can be cleared.
    #[test]
    fn review_remote() {
        let root = scratch_dir("settings-review");
        init_repo(&root);
        git(&root, &["remote", "add", "origin", "https://github.com/o/n.git"]);
        let mut e = edit(&[(Some("origin"), "origin", "https://github.com/o/n.git", false)], None);
        e.review_remote = Some("origin".into());
        save_settings(&root, &e).unwrap();
        assert_eq!(repo_settings(&root).unwrap().review_remote.as_deref(), Some("origin"));
        let mut e = edit(&[(Some("origin"), "upstream", "https://github.com/o/n.git", false)], None);
        e.review_remote = Some("upstream".into());
        save_settings(&root, &e).unwrap();
        assert_eq!(review::remote_setting(&root).as_deref(), Some("upstream"));
        // Not one of the remotes (removed in the same edit): refused.
        let mut e = edit(&[(Some("upstream"), "upstream", "https://github.com/o/n.git", true)], None);
        e.review_remote = Some("upstream".into());
        assert!(save_settings(&root, &e).is_err());
        save_settings(&root, &edit(&[(Some("upstream"), "upstream", "https://github.com/o/n.git", false)], None))
            .unwrap();
        assert_eq!(review::remote_setting(&root), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A remote named in a way the dialog wouldn't offer (git allows `team/up`)
    /// doesn't stop the other settings saving, but a new name like it is refused.
    #[test]
    fn keeps_existing_remote_names() {
        let root = scratch_dir("settings-slash");
        init_repo(&root);
        git(&root, &["remote", "add", "team/up", "u:team"]);
        let mut e = edit(&[(Some("team/up"), "team/up", "u:team", false)], Some("team/up"));
        e.user_email = Some("me@example.com".into());
        save_settings(&root, &e).unwrap();
        assert_eq!(local(&root, "user.email").as_deref(), Some("me@example.com"));
        assert!(save_settings(&root, &edit(&[(Some("team/up"), "team/x", "u:team", false)], None)).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn identity() {
        let root = scratch_dir("settings-identity");
        init_repo(&root);
        let mut e = edit(&[], None);
        e.user_name = Some(" Ada ".into());
        e.user_email = Some("ada@example.com".into());
        save_settings(&root, &e).unwrap();
        let s = repo_settings(&root).unwrap();
        assert_eq!((s.user_name.as_deref(), s.user_email.as_deref()), (Some("Ada"), Some("ada@example.com")));
        save_settings(&root, &edit(&[], None)).unwrap();
        let s = repo_settings(&root).unwrap();
        assert_eq!((s.user_name, s.user_email), (None, None));
        save_settings(&root, &edit(&[], None)).unwrap(); // nothing to change: fine
        let _ = std::fs::remove_dir_all(&root);
    }
}
