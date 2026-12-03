//! Helpers for tests that build throwaway git repos in the temp folder.

use crate::git::{canonical, run_str};
use std::path::{Path, PathBuf};

/// A fresh, empty folder for one test: `<temp>/gyttrium-<name>-<pid>`. Its
/// real path is used, since git reports paths with symlinks resolved (macOS's
/// temp folder is behind one). Tests remove it again when they pass.
pub fn scratch_dir(name: &str) -> PathBuf {
    let dir = canonical(&std::env::temp_dir()).join(format!("gyttrium-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run git in `dir` and return its output, failing the test if it fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    run_str(dir, args).unwrap()
}

/// Make `dir` (created if needed) a new repo on `main`, with a test identity
/// so commits work on machines without a global git config.
pub fn init_repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.email", "t@t"]);
    git(dir, &["config", "user.name", "T"]);
}
