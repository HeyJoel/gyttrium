mod diagnostics;
mod editor;
mod files;
mod forge;
mod git;
mod launch;
mod manage;
mod panics;
// Windows and Linux have no menu bar: the page draws the menu (lib/appMenu.ts).
#[cfg(target_os = "macos")]
mod menu;
mod review;
mod rewrite;
mod roots;
mod sysenv;
mod terminal;
#[cfg(test)]
mod testutil;
#[cfg(target_os = "macos")]
mod titlebar;
mod watcher;

use panics::Lock;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
// Used only by release builds (see run()).
#[cfg(all(debug_assertions, any(windows, target_os = "linux")))]
use tauri_plugin_single_instance as _;

// ---------------------------------------------------------------------------
// Persisted repo list
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct RootCfg {
    path: String,
    depth: usize,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Config {
    /// Repos added individually.
    repos: Vec<String>,
    /// Watched folders whose repos are listed automatically.
    roots: Vec<RootCfg>,
    /// Repos under a watched folder that the user removed from the list.
    hidden: Vec<String>,
    /// Worktree paths filed under "Parked" in the sidebar.
    parked: Vec<String>,
    /// The git program chosen in Settings (None = automatic).
    git_path: Option<String>,
}

struct AppState {
    config: Mutex<Config>,
    config_path: PathBuf,
    /// The live file watcher for the selected repo (replaced on switch).
    watch: Mutex<Option<watcher::Session>>,
    /// Counts `watch_repo` calls, so a slow, older call can't replace the
    /// watcher a newer one set up.
    watch_gen: AtomicU64,
    /// Watcher for the watched root folders.
    roots_watch: Mutex<Option<roots::RootWatch>>,
    /// The clone in progress, if any (for cancelling).
    clone: manage::ChildSlot,
    /// The push or rebase in progress, if any (for cancelling). The UI runs
    /// only one of them at a time, so they share a slot.
    push: manage::ChildSlot,
    /// Fetches and pulls in progress, by the UI's key for each (several can
    /// run at once), so `cancel_network` can stop one.
    network: Mutex<std::collections::HashMap<String, manage::ChildSlot>>,
    /// Kept between the About dialog's samples, because CPU use is measured as a change.
    sysinfo: Arc<Mutex<sysinfo::System>>,
    /// Requests from other apps to show a repo, branch or commit (`launch.rs`),
    /// kept until the page takes them, since one may come before it's loaded.
    open_requests: Mutex<Vec<launch::OpenRequest>>,
}

impl AppState {
    fn load(app: &AppHandle) -> Self {
        let dir = app.path().app_config_dir().unwrap_or_else(|_| PathBuf::from("."));
        let config_path = dir.join("repos.json");
        let config = std::fs::read(&config_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self {
            config: Mutex::new(config),
            config_path,
            watch: Mutex::new(None),
            watch_gen: AtomicU64::new(0),
            roots_watch: Mutex::new(None),
            clone: Default::default(),
            push: Default::default(),
            network: Default::default(),
            sysinfo: Default::default(),
            open_requests: Default::default(),
        }
    }

    fn save(&self, cfg: &Config) -> Result<(), String> {
        if let Some(dir) = self.config_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
        std::fs::write(&self.config_path, json).map_err(|e| e.to_string())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RepoInfo {
    path: String,
    name: String,
    /// False if the folder has gone missing or is no longer a repo.
    ok: bool,
    /// The watched folder this repo was found in (None = added by hand).
    root: Option<String>,
}

fn repo_info(path: &str) -> RepoInfo {
    let p = Path::new(path);
    RepoInfo {
        root: None,
        path: path.to_string(),
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string()),
        ok: p.exists(),
    }
}

/// A callback that sends each line of a long command's output to the UI as
/// `event` { key, line }; `key` tells the UI which operation it belongs to.
fn progress_emitter(app: &AppHandle, event: &'static str, key: String) -> impl Fn(&str) + Send + Sync + 'static {
    let app = app.clone();
    move |line| {
        let _ = app.emit(event, serde_json::json!({ "key": key, "line": line }));
    }
}

/// Run blocking git work off the main thread so the UI stays responsive.
async fn blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    match tauri::async_runtime::spawn_blocking(move || panics::in_command(f)).await {
        Ok(result) => result,
        // The panic hook has already printed the details to stderr.
        Err(tauri::Error::JoinError(e)) if e.is_panic() => Err(panics::describe(&*e.into_panic())),
        Err(e) => Err(e.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Manually added repos, then repos discovered under each watched folder.
#[tauri::command]
async fn list_repos(app: AppHandle) -> Result<Vec<RepoInfo>, String> {
    let (manual, roots, hidden) = {
        let state = app.state::<AppState>();
        let cfg = state.config.locked();
        (cfg.repos.clone(), cfg.roots.clone(), cfg.hidden.clone())
    };
    blocking(move || {
        // Repos a watched folder's scan finds are listed under it, even if
        // they were also added by hand (before the folder was watched).
        let mut scanned: Vec<RepoInfo> = Vec::new();
        for root in &roots {
            for found in manage::repos::scan_repos(&manage::expand_home(&root.path), root.depth) {
                if hidden.contains(&found.path) || scanned.iter().any(|r| r.path == found.path) {
                    continue;
                }
                scanned.push(RepoInfo { root: Some(root.path.clone()), ..repo_info(&found.path) });
            }
        }
        let mut out: Vec<RepoInfo> =
            manual.iter().filter(|m| !scanned.iter().any(|r| &r.path == *m)).map(|r| repo_info(r)).collect();
        out.extend(scanned);
        Ok(out)
    })
    .await
}

/// Re-register the watched folders. This walks each one a few levels deep,
/// so the commands below run it off the main thread (`blocking`): a large
/// folder such as ~/dev would otherwise stall the UI.
fn restart_root_watch(app: &AppHandle) {
    let state = app.state::<AppState>();
    let roots: Vec<_> = state.config.locked().roots.iter().map(|r| (manage::expand_home(&r.path), r.depth)).collect();
    let mut slot = state.roots_watch.locked();
    slot.take();
    *slot = roots::start(app.clone(), &roots);
}

/// Start watching a folder for repos. `hidden` are found repos to leave out.
#[tauri::command]
async fn add_root(app: AppHandle, path: String, depth: usize, hidden: Vec<String>) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut cfg = state.config.locked();
        cfg.roots.retain(|r| r.path != path);
        cfg.roots.push(RootCfg { path, depth: depth.min(3) });
        for h in hidden {
            if !cfg.hidden.contains(&h) {
                cfg.hidden.push(h);
            }
        }
        state.save(&cfg)?;
    }
    blocking(move || {
        restart_root_watch(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn remove_root(app: AppHandle, path: String) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        let mut cfg = state.config.locked();
        cfg.roots.retain(|r| r.path != path);
        state.save(&cfg)?;
    }
    blocking(move || {
        restart_root_watch(&app);
        Ok(())
    })
    .await
}

#[tauri::command]
fn list_roots(state: State<'_, AppState>) -> Vec<RootCfg> {
    state.config.locked().roots.clone()
}

/// Re-register folder watches (new sub-folders may have appeared).
#[tauri::command]
async fn refresh_root_watch(app: AppHandle) -> Result<(), String> {
    blocking(move || {
        restart_root_watch(&app);
        Ok(())
    })
    .await
}

/// Add a repo to the list. One that a watched folder's scan finds joins that
/// folder's repos (and comes back if it was removed from them); any other is
/// kept on the list of repos added by hand.
#[tauri::command]
async fn add_repo(app: AppHandle, path: String) -> Result<RepoInfo, String> {
    let roots = app.state::<AppState>().config.locked().roots.clone();
    let (root, watched) = blocking(move || {
        let picked = Path::new(&path);
        let root = git::resolve_repo_root(picked)?;
        let watched = manage::repos::scanned_by(&root, picked, roots.iter().map(|r| (r.path.as_str(), r.depth)));
        Ok((root.to_string_lossy().into_owned(), watched))
    })
    .await?;
    let state = app.state::<AppState>();
    let mut cfg = state.config.locked();
    let before = (cfg.repos.len(), cfg.hidden.len());
    if watched.is_some() {
        cfg.hidden.retain(|h| h != &root);
    } else if !cfg.repos.contains(&root) {
        cfg.repos.push(root.clone());
    }
    if (cfg.repos.len(), cfg.hidden.len()) != before {
        state.save(&cfg)?;
    }
    Ok(RepoInfo { root: watched, ..repo_info(&root) })
}

/// Remove a repo from the list. Repos found under a watched folder are
/// hidden instead, so they don't reappear on the next scan.
#[tauri::command]
fn remove_repo(path: String, from_root: bool, state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config.locked();
    cfg.repos.retain(|r| r != &path);
    if from_root && !cfg.hidden.contains(&path) {
        cfg.hidden.push(path);
    }
    state.save(&cfg)
}

#[tauri::command]
async fn list_worktrees(repo: String) -> Result<Vec<git::Worktree>, String> {
    blocking(move || git::list_worktrees(Path::new(&repo))).await
}

/// The user's configured email for this repo, used to de-emphasise own commits.
#[tauri::command]
async fn get_user_email(worktree: String) -> Result<Option<String>, String> {
    blocking(move || {
        Ok(git::run_str(Path::new(&worktree), &["config", "user.email"])
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()))
    })
    .await
}

#[tauri::command]
async fn worktree_status(worktree: String) -> Result<git::WorktreeStatus, String> {
    blocking(move || git::worktree_status(Path::new(&worktree))).await
}

#[tauri::command]
fn list_parked(state: State<'_, AppState>) -> Vec<String> {
    state.config.locked().parked.clone()
}

#[tauri::command]
fn set_parked(path: String, parked: bool, state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config.locked();
    cfg.parked.retain(|p| p != &path);
    if parked {
        cfg.parked.push(path);
    }
    state.save(&cfg)
}

#[tauri::command]
async fn get_log(
    worktree: String,
    rev: String,
    skip: usize,
    limit: usize,
    topo: Option<bool>,
) -> Result<Vec<git::Commit>, String> {
    blocking(move || git::log_ordered(Path::new(&worktree), &rev, skip, limit, topo.unwrap_or(true))).await
}

/// Commits in `rev` that match a search (see `git::search_log`).
#[tauri::command]
async fn search_log(
    worktree: String,
    rev: String,
    query: String,
    skip: usize,
    limit: usize,
    topo: Option<bool>,
) -> Result<Vec<git::Commit>, String> {
    blocking(move || git::search_log(Path::new(&worktree), &rev, &query, skip, limit, topo.unwrap_or(true))).await
}

/// Branch names for the "Compare against" picker.
#[tauri::command]
async fn list_branch_names(worktree: String) -> Result<Vec<String>, String> {
    blocking(move || Ok(git::list_branches(Path::new(&worktree)))).await
}

#[tauri::command]
async fn refs_fingerprint(worktree: String) -> Result<String, String> {
    blocking(move || git::refs_fingerprint(Path::new(&worktree))).await
}

#[tauri::command]
async fn get_branch_info(
    worktree: String,
    branch: Option<String>,
    base: Option<String>,
    head: Option<String>,
) -> Result<git::BranchInfo, String> {
    blocking(move || {
        let head = head.as_deref().unwrap_or("HEAD");
        Ok(git::branch_info_at(Path::new(&worktree), head, branch.as_deref(), base.as_deref()))
    })
    .await
}

/// Whether all of a branch's changes are already on base (see git::changes_on_base).
#[tauri::command]
async fn changes_on_base(worktree: String, base: String, branch: String) -> Result<Option<bool>, String> {
    blocking(move || git::changes_on_base(Path::new(&worktree), &base, &branch)).await
}

#[tauri::command]
async fn list_branch_refs(worktree: String) -> Result<Vec<git::BranchRef>, String> {
    blocking(move || git::branch_refs(Path::new(&worktree))).await
}

#[tauri::command]
async fn get_commit_details(worktree: String, sha: String) -> Result<git::CommitDetails, String> {
    blocking(move || git::commit_details(Path::new(&worktree), &sha)).await
}

#[tauri::command]
async fn get_changes(worktree: String, base: String, target: String) -> Result<Vec<git::FileChange>, String> {
    blocking(move || git::changes(Path::new(&worktree), &base, &target)).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FilePair {
    original: git::Blob,
    modified: git::Blob,
}

#[derive(Serialize)]
struct ImagePair {
    original: git::ImageSide,
    modified: git::ImageSide,
}

/// Both sides of an image file as data: URLs, for the image diff view.
#[tauri::command]
async fn get_image_pair(
    worktree: String,
    base: String,
    target: String,
    old_path: Option<String>,
    path: String,
) -> Result<ImagePair, String> {
    blocking(move || {
        let wt = Path::new(&worktree);
        let old = old_path.as_deref().unwrap_or(&path);
        let mut sides = git::read_many(wt, &[(&base, old), (&target, &path)]).into_iter();
        let (original, modified) = (sides.next().flatten(), sides.next().flatten());
        Ok(ImagePair { original: git::image_side(original, old), modified: git::image_side(modified, &path) })
    })
    .await
}

#[tauri::command]
async fn get_file_pair(
    worktree: String,
    base: String,
    target: String,
    old_path: Option<String>,
    path: String,
) -> Result<FilePair, String> {
    blocking(move || {
        let wt = Path::new(&worktree);
        let old = old_path.as_deref().unwrap_or(&path);
        let mut sides = git::read_blobs(wt, &[(&base, old), (&target, &path)]).into_iter();
        let (original, modified) = (sides.next().unwrap_or_default(), sides.next().unwrap_or_default());
        Ok(FilePair { original, modified })
    })
    .await
}

#[tauri::command]
async fn reword_commit(worktree: String, sha: String, message: String) -> Result<String, String> {
    blocking(move || rewrite::reword(Path::new(&worktree), &sha, &message)).await
}

#[tauri::command]
async fn squash_commits(worktree: String, oldest: String, newest: String, message: String) -> Result<String, String> {
    blocking(move || rewrite::squash(Path::new(&worktree), &oldest, &newest, &message)).await
}

#[tauri::command]
async fn reset_info(worktree: String, sha: String) -> Result<rewrite::ResetInfo, String> {
    blocking(move || rewrite::reset_info(Path::new(&worktree), &sha)).await
}

#[tauri::command]
async fn reset_to(worktree: String, sha: String, mode: String) -> Result<Option<String>, String> {
    blocking(move || rewrite::reset(Path::new(&worktree), &sha, &mode)).await
}

#[tauri::command]
async fn remotes_containing(worktree: String, sha: String) -> Result<Vec<String>, String> {
    blocking(move || Ok(rewrite::remotes_containing(Path::new(&worktree), &sha))).await
}

#[tauri::command]
async fn unpushed_commits(worktree: String) -> Result<Vec<String>, String> {
    blocking(move || rewrite::unpushed(Path::new(&worktree))).await
}

#[tauri::command]
async fn list_dir(worktree: String, dir: String) -> Result<Vec<files::DirEntry>, String> {
    blocking(move || files::list_dir(Path::new(&worktree), &dir)).await
}

#[tauri::command]
async fn repo_icon(repo: String) -> Result<Option<String>, String> {
    blocking(move || files::repo_icon(Path::new(&repo))).await
}

#[tauri::command]
async fn all_files(worktree: String) -> Result<Vec<String>, String> {
    blocking(move || files::all_files(Path::new(&worktree))).await
}

#[tauri::command]
async fn dirty_paths(worktree: String) -> Result<Vec<files::DirtyPath>, String> {
    blocking(move || files::dirty_paths(Path::new(&worktree))).await
}

#[tauri::command]
async fn path_history(
    worktree: String,
    rev: Option<String>,
    path: String,
    is_dir: bool,
    skip: usize,
    limit: usize,
) -> Result<Vec<files::HistoryEntry>, String> {
    blocking(move || {
        files::path_history(Path::new(&worktree), rev.as_deref().unwrap_or("HEAD"), &path, is_dir, skip, limit)
    })
    .await
}

/// For lines of `path` at commit `rev`, the commit that last changed each (to place review threads).
#[tauri::command]
async fn line_origins(
    worktree: String,
    rev: String,
    path: String,
    lines: Vec<u32>,
) -> Result<Vec<Option<files::LineOrigin>>, String> {
    blocking(move || files::line_origins(Path::new(&worktree), &rev, &path, &lines)).await
}

#[tauri::command]
async fn blame_file(worktree: String, rev: Option<String>, path: String) -> Result<files::Blame, String> {
    blocking(move || files::blame(Path::new(&worktree), rev.as_deref(), &path)).await
}

#[tauri::command]
async fn read_text_file(worktree: String, path: String) -> Result<files::EditableFile, String> {
    blocking(move || files::read_text(Path::new(&worktree), &path)).await
}

/// Why a working file can't be quick-edited, or null if it can. With `rev` (editing from that commit),
/// the file must also still be as committed there.
#[tauri::command]
async fn text_edit_refusal(worktree: String, path: String, rev: Option<String>) -> Result<Option<String>, String> {
    blocking(move || {
        let wt = Path::new(&worktree);
        Ok(match rev {
            Some(rev) => files::edit_refusal_at(wt, &path, &rev),
            None => files::edit_refusal(wt, &path),
        })
    })
    .await
}

#[tauri::command]
async fn write_text_file(
    worktree: String,
    path: String,
    text: String,
    bom: bool,
    expected: Option<String>,
) -> Result<String, String> {
    blocking(move || files::write_text(Path::new(&worktree), &path, &text, bom, expected.as_deref())).await
}

#[tauri::command]
async fn image_data_url(worktree: String, path: String, rev: Option<String>) -> Result<String, String> {
    blocking(move || files::image_data_url(Path::new(&worktree), &path, rev.as_deref())).await
}

/// A text file as committed at `rev` (for previewing a file that isn't on disk).
#[tauri::command]
async fn read_text_at(worktree: String, rev: String, path: String) -> Result<String, String> {
    blocking(move || files::text_at(Path::new(&worktree), &rev, &path)).await
}

#[tauri::command]
async fn revert_paths(worktree: String, paths: Vec<String>) -> Result<usize, String> {
    blocking(move || files::revert_paths(Path::new(&worktree), &paths)).await
}

#[tauri::command]
async fn path_exists(worktree: String, path: String) -> Result<bool, String> {
    blocking(move || files::path_exists(Path::new(&worktree), &path)).await
}

#[tauri::command]
async fn delete_paths(worktree: String, paths: Vec<String>) -> Result<usize, String> {
    blocking(move || files::delete_paths(Path::new(&worktree), &paths)).await
}

#[tauri::command]
async fn rename_path(worktree: String, path: String, new_path: String) -> Result<String, String> {
    blocking(move || files::rename_path(Path::new(&worktree), &path, &new_path)).await
}

#[tauri::command]
async fn commit_paths(worktree: String, message: String, paths: Vec<String>, amend: bool) -> Result<String, String> {
    blocking(move || files::commit(Path::new(&worktree), &message, &paths, amend)).await
}

/// Who a commit in this worktree would be by ("Name <email>").
#[tauri::command]
async fn commit_identity(worktree: String) -> Result<String, String> {
    blocking(move || files::commit_identity(Path::new(&worktree))).await
}

#[tauri::command]
async fn scan_repos(root: String, depth: usize) -> Result<Vec<manage::repos::FoundRepo>, String> {
    blocking(move || Ok(manage::repos::scan_repos(&manage::expand_home(&root), depth.min(3)))).await
}

#[tauri::command]
fn repo_name_from_url(url: String) -> String {
    manage::repos::repo_name_from_url(&url)
}

/// Clone `url` into `dest`, emitting `clone-progress` lines (tagged with the key `clone`); returns the path.
#[tauri::command]
async fn clone_repo(app: AppHandle, url: String, dest: String) -> Result<String, String> {
    let slot = app.state::<AppState>().clone.clone();
    let on_line = progress_emitter(&app, "clone-progress", "clone".into());
    blocking(move || {
        manage::repos::clone(&url, &manage::expand_home(&dest), slot, on_line).map(|p| p.to_string_lossy().into_owned())
    })
    .await
}

/// The branch a new repository starts on (`init.defaultBranch`, else main).
#[tauri::command]
async fn default_branch() -> Result<String, String> {
    blocking(|| Ok(manage::repos::default_branch())).await
}

/// What creating a repository at `dest` would do (for the dialog's note).
#[tauri::command]
async fn init_target(dest: String) -> Result<manage::repos::InitTarget, String> {
    blocking(move || Ok(manage::repos::init_target(&manage::expand_home(&dest)))).await
}

/// Make `dest` a new repository on `branch`, with `remote` as origin if given.
#[tauri::command]
async fn init_repo(dest: String, branch: String, remote: String) -> Result<manage::repos::InitResult, String> {
    blocking(move || manage::repos::init(&manage::expand_home(&dest), &branch, &remote)).await
}

#[tauri::command]
fn cancel_clone(state: State<'_, AppState>) {
    manage::cancel(&state.clone);
}

#[tauri::command]
async fn add_worktree(
    repo: String,
    path: String,
    new_branch: Option<String>,
    start: Option<String>,
) -> Result<String, String> {
    blocking(move || {
        let path = manage::expand_home(&path).to_string_lossy().into_owned();
        manage::worktrees::add_worktree(Path::new(&repo), &path, new_branch.as_deref(), start.as_deref())
    })
    .await
}

#[tauri::command]
async fn worktree_remove_info(repo: String, path: String) -> Result<manage::worktrees::RemoveInfo, String> {
    blocking(move || manage::worktrees::remove_info(Path::new(&repo), &path)).await
}

#[tauri::command]
async fn remove_worktree(repo: String, path: String, force: bool, delete_branch: String) -> Result<(), String> {
    blocking(move || manage::worktrees::remove_worktree(Path::new(&repo), &path, force, &delete_branch)).await
}

/// Whether a branch, remote branch or tag has a commit (see git::commit_on_a_ref).
#[tauri::command]
async fn commit_on_a_ref(repo: String, sha: String) -> Result<bool, String> {
    blocking(move || git::commit_on_a_ref(Path::new(&repo), &sha)).await
}

#[tauri::command]
async fn clean_up_worktrees(repo: String, paths: Vec<String>) -> Result<usize, String> {
    blocking(move || manage::worktrees::clean_up_worktrees(Path::new(&repo), &paths)).await
}

#[tauri::command]
async fn unlock_worktree(repo: String, path: String) -> Result<(), String> {
    blocking(move || manage::worktrees::unlock_worktree(Path::new(&repo), &path)).await
}

/// Run a fetch or pull under `key`, with its process where `cancel_network`
/// can find it.
async fn network_op<T, F>(app: &AppHandle, key: String, op: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(manage::ChildSlot) -> Result<T, String> + Send + 'static,
{
    let slot = manage::ChildSlot::default();
    app.state::<AppState>().network.locked().insert(key.clone(), slot.clone());
    let result = blocking(move || op(slot)).await;
    app.state::<AppState>().network.locked().remove(&key);
    result
}

#[tauri::command]
async fn fetch_repo(app: AppHandle, repo: String, key: String, unattended: bool) -> Result<String, String> {
    network_op(&app, key, move |slot| manage::remote::fetch_all(Path::new(&repo), unattended, slot)).await
}

#[tauri::command]
async fn fetch_remote(app: AppHandle, repo: String, remote: String, key: String) -> Result<String, String> {
    network_op(&app, key, move |slot| manage::remote::fetch_remote(Path::new(&repo), &remote, slot)).await
}

#[tauri::command]
async fn pull_worktree(app: AppHandle, worktree: String, autostash: bool, key: String) -> Result<String, String> {
    network_op(&app, key, move |slot| manage::remote::pull_worktree(Path::new(&worktree), autostash, slot)).await
}

#[tauri::command]
async fn pull_info(repo: String, branch: String) -> Result<Option<manage::remote::PullInfo>, String> {
    blocking(move || manage::remote::pull_info(Path::new(&repo), &branch)).await
}

#[tauri::command]
async fn track_remote(repo: String, branch: String, remote: String) -> Result<String, String> {
    blocking(move || manage::remote::track_remote(Path::new(&repo), &branch, &remote)).await
}

#[tauri::command]
async fn update_branch(app: AppHandle, repo: String, branch: String, key: String) -> Result<String, String> {
    network_op(&app, key, move |slot| manage::remote::update_branch(Path::new(&repo), &branch, slot)).await
}

#[tauri::command]
async fn fetch_remote_branch(app: AppHandle, repo: String, branch: String, key: String) -> Result<String, String> {
    network_op(&app, key, move |slot| manage::remote::fetch_remote_branch(Path::new(&repo), &branch, slot)).await
}

/// Find a pull request by number and fetch its branch (or, from a fork, its commits into `pr/<number>`).
#[tauri::command]
async fn find_pull_request(
    app: AppHandle,
    repo: String,
    number: u64,
    key: String,
) -> Result<manage::remote::FoundPullRequest, String> {
    network_op(&app, key, move |slot| manage::remote::find_pull_request(Path::new(&repo), number, slot)).await
}

/// Pull request numbers and head commits on a remote, as `[number, sha]` pairs.
#[tauri::command]
async fn pull_request_heads(
    app: AppHandle,
    repo: String,
    remote: String,
    key: String,
) -> Result<Vec<(u64, String)>, String> {
    network_op(&app, key, move |slot| manage::remote::pull_request_heads(Path::new(&repo), &remote, slot)).await
}

/// A repo's remotes' names, and the web pages of those that have one.
#[tauri::command]
async fn remotes(repo: String) -> Result<forge::Remotes, String> {
    blocking(move || Ok(forge::remotes(Path::new(&repo)))).await
}

/// Where to link a commit on the web: see `forge::web_target`.
#[tauri::command]
async fn web_target(worktree: String, sha: String) -> Result<Option<forge::WebTarget>, String> {
    blocking(move || forge::web_target(Path::new(&worktree), &sha)).await
}

// --- pull request comments (review/) ---

/// The remote whose pull request comments the repo shows (set in Repository settings), if any.
#[tauri::command]
async fn review_remote(repo: String) -> Result<Option<String>, String> {
    blocking(move || Ok(review::remote_setting(Path::new(&repo)))).await
}

/// Who the site's command-line tool is signed in as, checked online.
#[tauri::command]
async fn review_account(repo: String, remote: String) -> Result<review::Account, String> {
    blocking(move || review::account(Path::new(&repo), &remote)).await
}

/// The pull request whose head is `branch` on the remote's site, if any.
#[tauri::command]
async fn review_find(
    repo: String,
    remote: String,
    branch: String,
) -> Result<Option<review::PullRequestSummary>, String> {
    blocking(move || review::find(Path::new(&repo), &remote, &branch)).await
}

#[tauri::command]
async fn review_conversation(repo: String, remote: String, number: u64) -> Result<review::Conversation, String> {
    blocking(move || review::conversation(Path::new(&repo), &remote, number)).await
}

#[tauri::command]
async fn review_reply(
    repo: String,
    remote: String,
    thread: String,
    body: String,
) -> Result<review::ReviewComment, String> {
    blocking(move || review::reply(Path::new(&repo), &remote, &thread, &body)).await
}

#[tauri::command]
async fn review_set_resolved(repo: String, remote: String, thread: String, resolved: bool) -> Result<(), String> {
    blocking(move || review::set_resolved(Path::new(&repo), &remote, &thread, resolved)).await
}

/// React to a comment, review or pull request (`subject`, its id), or take the reaction back (`on` false).
#[tauri::command]
async fn review_react(
    repo: String,
    remote: String,
    subject: String,
    content: String,
    on: bool,
) -> Result<Vec<review::Reaction>, String> {
    blocking(move || review::react(Path::new(&repo), &remote, &subject, &content, on)).await
}

/// An image attached to a pull request comment (`from`, by id, if known), as a data URL or (unless `data`) a
/// signed URL.
#[tauri::command]
async fn review_image(
    repo: String,
    remote: String,
    url: String,
    from: Option<String>,
    data: bool,
) -> Result<String, String> {
    blocking(move || review::image(Path::new(&repo), &remote, &url, from.as_deref(), data)).await
}

/// Post a review at `commit`: a summary and comments on lines (`pr` is its id from the conversation).
#[tauri::command]
async fn review_submit(
    repo: String,
    remote: String,
    pr: String,
    pending: Option<String>,
    commit: String,
    verdict: String,
    summary: String,
    threads: Vec<review::NewThread>,
) -> Result<(), String> {
    blocking(move || {
        review::submit(Path::new(&repo), &remote, &pr, pending.as_deref(), &commit, &verdict, &summary, &threads)
    })
    .await
}

/// Delete a comment, or a review not submitted yet (`kind`: comment, thread_comment or review).
#[tauri::command]
async fn review_delete(repo: String, remote: String, kind: String, subject: String) -> Result<(), String> {
    blocking(move || review::delete(Path::new(&repo), &remote, &kind, &subject)).await
}

/// Change a comment's, review's or the pull request's text (`kind`: comment, thread_comment, review or
/// pull_request); returns the text as saved.
#[tauri::command]
async fn review_edit(
    repo: String,
    remote: String,
    kind: String,
    subject: String,
    body: String,
) -> Result<String, String> {
    blocking(move || review::edit(Path::new(&repo), &remote, &kind, &subject, &body)).await
}

/// A comment on the pull request itself (`pr` is its id from the conversation).
#[tauri::command]
async fn review_comment(
    repo: String,
    remote: String,
    pr: String,
    body: String,
) -> Result<review::ReviewComment, String> {
    blocking(move || review::comment(Path::new(&repo), &remote, &pr, &body)).await
}

/// Stop the fetch or pull running under `key` (it then ends with "cancelled").
#[tauri::command]
fn cancel_network(key: String, state: State<'_, AppState>) {
    let slot = state.network.locked().get(&key).cloned();
    if let Some(slot) = slot {
        manage::cancel(&slot);
    }
}

#[tauri::command]
async fn push_info(
    repo: String,
    branch: String,
    remote: Option<String>,
    own_name: Option<bool>,
) -> Result<manage::remote::PushInfo, String> {
    blocking(move || manage::remote::push_info(Path::new(&repo), &branch, remote.as_deref(), own_name)).await
}

/// Push, emitting `push-progress` { key, line } for each line of output.
#[tauri::command]
async fn push_branch(
    app: AppHandle,
    repo: String,
    branch: String,
    remote: Option<String>,
    own_name: Option<bool>,
    force_with_lease: bool,
    no_verify: bool,
    tags: Vec<String>,
    key: String,
) -> Result<String, String> {
    let slot = app.state::<AppState>().push.clone();
    let on_line = progress_emitter(&app, "push-progress", key);
    blocking(move || {
        manage::remote::push_streaming(
            Path::new(&repo),
            &branch,
            remote.as_deref(),
            own_name,
            force_with_lease,
            no_verify,
            &tags,
            slot,
            on_line,
        )
    })
    .await
}

#[tauri::command]
fn cancel_push(state: State<'_, AppState>) {
    manage::cancel(&state.push);
}

#[tauri::command]
async fn rename_branch(repo: String, old: String, new: String, unset_upstream: bool) -> Result<(), String> {
    blocking(move || manage::branches::rename_branch(Path::new(&repo), &old, &new, unset_upstream)).await
}

#[tauri::command]
async fn create_branch(worktree: String, name: String, start: Option<String>, switch: bool) -> Result<(), String> {
    blocking(move || manage::branches::create_branch(Path::new(&worktree), &name, start.as_deref(), switch)).await
}

#[tauri::command]
async fn delete_branch(repo: String, name: String, remote_too: bool) -> Result<(), String> {
    blocking(move || manage::branches::delete_branch(Path::new(&repo), &name, remote_too)).await
}

#[tauri::command]
async fn delete_remote_branch(repo: String, branch: String) -> Result<(), String> {
    blocking(move || manage::branches::delete_remote_branch(Path::new(&repo), &branch)).await
}

/// A clone URL on the clipboard, if that's all it holds (for the Clone dialog).
#[tauri::command]
fn clipboard_git_url(app: AppHandle) -> Option<String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    app.clipboard().read_text().ok().and_then(|t| manage::repos::git_url_in(&t))
}

#[tauri::command]
async fn switch_branch(worktree: String, branch: Option<String>, create: Option<String>) -> Result<(), String> {
    blocking(move || manage::branches::switch_branch(Path::new(&worktree), branch.as_deref(), create.as_deref())).await
}

#[tauri::command]
async fn open_default(path: String) -> Result<(), String> {
    blocking(move || terminal::open_default(&manage::expand_home(&path))).await
}

/// macOS: a double-click on the title strip's empty space. Does what the
/// system's "Double-click a window's title bar to" setting says.
#[tauri::command]
fn title_bar_double_click(window: tauri::Window) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return titlebar::double_click(&window);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("Only used on macOS".into())
    }
}

/// Restart into a newly installed update.
///
/// On macOS, Tauri's own restart runs `open -n` while this process is still
/// running, which forces a second instance: the Dock gives it a tile of its own
/// next to a pinned one. Instead a small shell waits for this process to quit
/// and then opens the app the usual way, so it lands on the pinned tile.
#[tauri::command]
fn relaunch_after_update(app: AppHandle) {
    #[cfg(target_os = "macos")]
    if let Some(bundle) = std::env::current_exe().ok().and_then(|exe| app_bundle(&exe)) {
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;
        // Gives up waiting after 10s and opens it anyway.
        const SCRIPT: &str = r#"i=0; while kill -0 "$1" 2>/dev/null && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done; exec /usr/bin/open "$2""#;
        let spawned = std::process::Command::new("/bin/sh")
            .args(["-c", SCRIPT, "sh"])
            .arg(std::process::id().to_string())
            .arg(&bundle)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // Its own process group, so it outlives this one.
            .process_group(0)
            .spawn();
        if spawned.is_ok() {
            app.exit(0);
            return;
        }
    }
    app.restart();
}

/// The `.app` bundle an executable runs from (`X.app/Contents/MacOS/x`).
#[cfg(target_os = "macos")]
fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

#[tauri::command]
fn editor_presets() -> Vec<editor::Preset> {
    editor::presets()
}

#[tauri::command]
async fn open_editor(path: String, preset: String, custom: String) -> Result<(), String> {
    blocking(move || editor::open(&manage::expand_home(&path), &preset, &custom)).await
}

/// The About dialog's facts about the app and its surroundings.
#[tauri::command]
fn app_info(app: AppHandle, state: State<'_, AppState>) -> diagnostics::AppInfo {
    let dir = state.config_path.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    diagnostics::info(app.package_info().version.to_string(), dir)
}

/// What the app (and the processes that work for it) is using now. Polled while the About dialog is open.
#[tauri::command]
async fn app_usage(state: State<'_, AppState>) -> Result<diagnostics::Usage, String> {
    let sys = state.sysinfo.clone();
    // Reading every process takes a few milliseconds, so it stays off the UI thread like the rest.
    blocking(move || Ok(diagnostics::usage(&mut sys.locked()))).await
}

#[tauri::command]
async fn git_info() -> Result<git::GitInfo, String> {
    blocking(|| Ok(git::info_for(&git::binary()))).await
}

/// Check a git program without saving it (for the Settings field).
#[tauri::command]
async fn check_git(path: String) -> Result<git::GitInfo, String> {
    blocking(move || {
        let p = path.trim();
        Ok(git::info_for(if p.is_empty() { git::auto_binary() } else { p }))
    })
    .await
}

/// Use this git from now on (empty = automatic). Refused if it doesn't run.
#[tauri::command]
async fn set_git_path(state: State<'_, AppState>, path: String) -> Result<git::GitInfo, String> {
    let p = path.trim().to_string();
    let info = {
        let p = p.clone();
        blocking(move || Ok(git::info_for(if p.is_empty() { git::auto_binary() } else { &p }))).await?
    };
    if let Some(e) = &info.error {
        return Err(e.clone());
    }
    let mut cfg = state.config.locked();
    cfg.git_path = (!p.is_empty()).then_some(p);
    git::set_binary_override(cfg.git_path.clone());
    state.save(&cfg)?;
    Ok(info)
}

#[tauri::command]
async fn list_tags(repo: String) -> Result<Vec<manage::tags::Tag>, String> {
    blocking(move || manage::tags::list_tags(Path::new(&repo))).await
}

#[tauri::command]
async fn create_tag(repo: String, name: String, sha: String, message: String) -> Result<(), String> {
    blocking(move || manage::tags::create_tag(Path::new(&repo), &name, &sha, &message)).await
}

/// The remote tags go to (origin, else the first), or None without one.
#[tauri::command]
async fn tag_remote(repo: String) -> Result<Option<String>, String> {
    blocking(move || Ok(manage::tags::tag_remote(Path::new(&repo)).ok())).await
}

#[tauri::command]
async fn repo_settings(repo: String) -> Result<manage::settings::RepoSettings, String> {
    blocking(move || manage::settings::repo_settings(Path::new(&repo))).await
}

/// Save the Repository settings dialog; returns the remotes it added.
#[tauri::command]
async fn save_repo_settings(repo: String, edit: manage::settings::SettingsEdit) -> Result<Vec<String>, String> {
    blocking(move || manage::settings::save_settings(Path::new(&repo), &edit)).await
}

#[tauri::command]
async fn tag_push_info(worktree: String, name: String) -> Result<manage::tags::TagPushInfo, String> {
    blocking(move || manage::tags::tag_push_info(Path::new(&worktree), &name)).await
}

#[tauri::command]
async fn push_tag(repo: String, name: String) -> Result<String, String> {
    blocking(move || manage::tags::push_tag(Path::new(&repo), &name)).await
}

#[tauri::command]
async fn delete_tag(repo: String, name: String, remote_too: bool) -> Result<(), String> {
    blocking(move || manage::tags::delete_tag(Path::new(&repo), &name, remote_too)).await
}

#[tauri::command]
async fn rebase_state(worktree: String) -> Result<Option<manage::rebase::RebaseState>, String> {
    blocking(move || Ok(manage::rebase::rebase_state(Path::new(&worktree)))).await
}

#[tauri::command]
async fn merge_preview(repo: String, into: String, from: String) -> Result<manage::merge::MergePreview, String> {
    blocking(move || manage::merge::merge_preview(Path::new(&repo), &into, &from)).await
}

/// Start a merge, emitting `merge-progress` { key, line } as it runs.
#[tauri::command]
async fn merge_start(
    app: AppHandle,
    repo: String,
    into: String,
    from: String,
    mode: manage::merge::MergeMode,
    autostash: bool,
    key: String,
) -> Result<String, String> {
    let slot = app.state::<AppState>().push.clone();
    let on_line = progress_emitter(&app, "merge-progress", key);
    blocking(move || manage::merge::merge_start(Path::new(&repo), &into, &from, mode, autostash, slot, on_line)).await
}

#[tauri::command]
async fn merge_state(worktree: String) -> Result<Option<manage::merge::MergeState>, String> {
    blocking(move || Ok(manage::merge::merge_state(Path::new(&worktree)))).await
}

#[tauri::command]
async fn merge_continue(worktree: String) -> Result<String, String> {
    blocking(move || manage::merge::merge_continue(Path::new(&worktree))).await
}

#[tauri::command]
async fn merged_branch_deletable(repo: String, branch: String) -> Result<Option<manage::merge::Deletable>, String> {
    blocking(move || Ok(manage::merge::deletable(Path::new(&repo), &branch))).await
}

#[tauri::command]
async fn delete_merged_branch(
    repo: String,
    branch: String,
    into: String,
    squashed: bool,
    remote_too: bool,
) -> Result<(), String> {
    blocking(move || manage::merge::delete_merged(Path::new(&repo), &branch, &into, squashed, remote_too)).await
}

#[tauri::command]
async fn squash_message(worktree: String, from: String, into: String) -> Result<String, String> {
    blocking(move || Ok(manage::merge::squash_message(Path::new(&worktree), &from, &into))).await
}

#[tauri::command]
async fn squash_commit(worktree: String, message: String) -> Result<Option<String>, String> {
    blocking(move || manage::merge::squash_commit(Path::new(&worktree), &message)).await
}

#[tauri::command]
async fn squash_abort(worktree: String) -> Result<(), String> {
    blocking(move || manage::merge::squash_abort(Path::new(&worktree))).await
}

#[tauri::command]
async fn merge_abort(worktree: String) -> Result<(), String> {
    blocking(move || manage::merge::merge_abort(Path::new(&worktree))).await
}

/// Start a rebase, emitting `rebase-progress` { key, line } as it runs.
#[tauri::command]
async fn rebase_start(
    app: AppHandle,
    worktree: String,
    onto: String,
    since: Option<String>,
    autostash: bool,
    key: String,
) -> Result<String, String> {
    let slot = app.state::<AppState>().push.clone();
    let on_line = progress_emitter(&app, "rebase-progress", key);
    blocking(move || {
        manage::rebase::rebase_start(Path::new(&worktree), &onto, since.as_deref(), autostash, slot, on_line)
    })
    .await
}

#[tauri::command]
async fn rebase_continue(app: AppHandle, worktree: String, key: String) -> Result<String, String> {
    let slot = app.state::<AppState>().push.clone();
    let on_line = progress_emitter(&app, "rebase-progress", key);
    blocking(move || manage::rebase::rebase_continue(Path::new(&worktree), slot, on_line)).await
}

#[tauri::command]
async fn rebase_skip(worktree: String) -> Result<String, String> {
    blocking(move || manage::rebase::rebase_skip(Path::new(&worktree))).await
}

#[tauri::command]
async fn rebase_abort(worktree: String) -> Result<(), String> {
    blocking(move || manage::rebase::rebase_abort(Path::new(&worktree))).await
}

#[tauri::command]
fn terminal_presets() -> Vec<terminal::Preset> {
    terminal::presets()
}

#[tauri::command]
async fn open_terminal(path: String, preset: String, custom: String) -> Result<(), String> {
    blocking(move || terminal::open(&manage::expand_home(&path), &preset, &custom)).await
}

/// Watch `repo`'s worktrees for changes, replacing any previous watch.
/// Returns a warning if file watching had to be limited.
#[tauri::command]
async fn watch_repo(app: AppHandle, repo: String, worktrees: Vec<String>) -> Result<Option<String>, String> {
    let handle = app.clone();
    let state = app.state::<AppState>();
    let ticket = state.watch_gen.fetch_add(1, Ordering::SeqCst) + 1;
    // Stop the old watcher first so we never hold two sets of watches.
    state.watch.locked().take();
    let (session, warning) = blocking(move || watcher::start(handle, Path::new(&repo), &worktrees)).await?;
    // Calls overlap when the worktree list changes quickly (an agent adding
    // worktrees, or switching repos). Keep this watcher only if no newer call
    // started meanwhile: otherwise it watches an out-of-date set of worktrees
    // and would replace the current one if it finished last.
    let mut slot = state.watch.locked();
    if state.watch_gen.load(Ordering::SeqCst) == ticket {
        *slot = Some(session);
    }
    Ok(warning)
}

// --- opening from other apps (launch.rs) ---

/// Queue a request from another app for the page, and bring the window forward.
fn deliver_open_request(app: &AppHandle, req: Result<launch::OpenRequest, String>) {
    let req = req.unwrap_or_else(launch::OpenRequest::failed);
    if let Some(state) = app.try_state::<AppState>() {
        state.open_requests.locked().push(req);
    }
    let _ = app.emit("open-request", ());
    focus_window(app);
}

fn focus_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The requests from other apps that haven't been shown yet.
#[tauri::command]
fn take_open_requests(state: State<AppState>) -> Vec<launch::OpenRequest> {
    std::mem::take(&mut *state.open_requests.locked())
}

/// The repo and worktree a path is in.
#[tauri::command]
async fn locate_path(path: String) -> Result<launch::Located, String> {
    blocking(move || launch::locate(&manage::expand_home(&path))).await
}

/// The name to show a branch or tag by (see `launch::find_branch`).
#[tauri::command]
async fn find_branch(repo: String, name: String) -> Result<Option<String>, String> {
    blocking(move || Ok(launch::find_branch(Path::new(&repo), &name))).await
}

/// A commit and where it sits in `head`'s history (see `launch::find_commit`).
#[tauri::command]
async fn find_commit(
    worktree: String,
    rev: String,
    head: String,
    base: Option<String>,
) -> Result<Option<launch::FoundCommit>, String> {
    blocking(move || launch::find_commit(Path::new(&worktree), &rev, &head, base.as_deref())).await
}

/// A remote URL's repo home page, to match it with a repo's remotes.
#[tauri::command]
fn web_home(url: String) -> Option<String> {
    forge::web_home(&url)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // First, while still single-threaded: pick up the user's shell PATH so
    // git, `code` etc. are found when launched from the Dock or a launcher.
    sysenv::import_login_shell_path();
    // macOS: a command line becomes a link for the system to hand to the app,
    // so it starts as usual rather than tied to the terminal (see launch.rs).
    #[cfg(target_os = "macos")]
    if let Some(url) = launch::cli_url() {
        let opened = std::process::Command::new("open").arg(&url).status();
        if opened.is_ok_and(|s| s.success()) {
            std::process::exit(0);
        }
        // Most likely the system doesn't know the gyttrium: scheme yet: the app hasn't been opened from
        // Finder since it was installed (or this is a dev build).
        eprintln!("gyttrium: couldn't hand {url} to the app. Open Gyttrium once from Finder, then try again.");
        std::process::exit(1);
    }
    let builder = tauri::Builder::default();
    // Windows and Linux: a link or command line starts another copy of the app,
    // which hands its arguments to this one and quits. Release builds only, so a
    // dev build can run beside the installed app.
    #[cfg(all(not(debug_assertions), any(windows, target_os = "linux")))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
        match launch::from_args(args, Path::new(&cwd)) {
            Some(req) => deliver_open_request(app, req),
            // Started again without arguments: bring the window forward.
            None => focus_window(app),
        }
    }));
    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            let state = AppState::load(app.handle());
            git::set_binary_override(state.config.locked().git_path.clone());
            app.manage(state);
            panics::install(app.handle().clone());
            #[cfg(target_os = "macos")]
            menu::install(app)?;
            restart_root_watch(app.handle());
            // A link or command line this copy was started with (on macOS, links come as events).
            if let Ok(cwd) = std::env::current_dir()
                && let Some(req) = launch::from_args(std::env::args(), &cwd)
            {
                deliver_open_request(app.handle(), req);
            }
            #[cfg(target_os = "macos")]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |e| {
                    for url in e.urls() {
                        deliver_open_request(&handle, launch::from_url(url.as_str()));
                    }
                });
            }
            // An AppImage isn't installed, so register the link scheme for it here.
            #[cfg(all(target_os = "linux", not(debug_assertions)))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let _ = app.deep_link().register_all();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            take_open_requests,
            locate_path,
            find_branch,
            find_commit,
            web_home,
            list_repos,
            add_repo,
            remove_repo,
            add_root,
            remove_root,
            refresh_root_watch,
            list_roots,
            list_worktrees,
            worktree_status,
            list_parked,
            set_parked,
            get_user_email,
            get_log,
            search_log,
            get_branch_info,
            refs_fingerprint,
            list_branch_refs,
            changes_on_base,
            list_branch_names,
            get_commit_details,
            get_changes,
            get_file_pair,
            get_image_pair,
            reword_commit,
            squash_commits,
            remotes_containing,
            unpushed_commits,
            reset_info,
            reset_to,
            watch_repo,
            list_dir,
            dirty_paths,
            all_files,
            repo_icon,
            path_history,
            revert_paths,
            delete_paths,
            path_exists,
            rename_path,
            blame_file,
            line_origins,
            read_text_file,
            text_edit_refusal,
            write_text_file,
            image_data_url,
            read_text_at,
            commit_paths,
            commit_identity,
            scan_repos,
            repo_name_from_url,
            clone_repo,
            cancel_clone,
            default_branch,
            init_target,
            init_repo,
            add_worktree,
            worktree_remove_info,
            remove_worktree,
            clean_up_worktrees,
            commit_on_a_ref,
            unlock_worktree,
            terminal_presets,
            fetch_repo,
            pull_worktree,
            fetch_remote,
            pull_info,
            track_remote,
            update_branch,
            fetch_remote_branch,
            find_pull_request,
            pull_request_heads,
            remotes,
            web_target,
            review_remote,
            review_account,
            review_find,
            review_conversation,
            review_reply,
            review_set_resolved,
            review_comment,
            review_edit,
            review_delete,
            review_submit,
            review_image,
            review_react,
            cancel_network,
            push_info,
            push_branch,
            cancel_push,
            app_info,
            app_usage,
            git_info,
            check_git,
            set_git_path,
            list_tags,
            create_tag,
            push_tag,
            tag_push_info,
            repo_settings,
            save_repo_settings,
            tag_remote,
            delete_tag,
            rebase_state,
            merge_preview,
            merge_start,
            merge_state,
            merge_continue,
            merge_abort,
            delete_merged_branch,
            merged_branch_deletable,
            squash_message,
            squash_commit,
            squash_abort,
            rebase_start,
            rebase_continue,
            rebase_skip,
            rebase_abort,
            rename_branch,
            switch_branch,
            create_branch,
            delete_branch,
            delete_remote_branch,
            clipboard_git_url,
            open_terminal,
            open_default,
            editor_presets,
            title_bar_double_click,
            relaunch_after_update,
            open_editor,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::blocking;

    #[test]
    fn blocking_turns_a_panic_into_an_error() {
        let result: Result<(), String> = tauri::async_runtime::block_on(blocking(|| panic!("bad line")));
        let err = result.unwrap_err();
        assert!(err.contains("internal error: bad line"), "{err}");
        let ok = tauri::async_runtime::block_on(blocking(|| Ok::<_, String>(7)));
        assert_eq!(ok, Ok(7));
    }
}
