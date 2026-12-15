//! Running a site's command-line tool (`gh`): finding it, and running it
//! without a console window, prompts, colour or pager, with a time limit.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long one call may take before it's given up on.
const TIMEOUT: Duration = Duration::from_secs(45);

/// Find a tool: on PATH (which includes the login shell's), then where its
/// installers put it, for an app started before PATH was set up.
pub fn find(bin: &str, known: &[&str]) -> Option<PathBuf> {
    crate::sysenv::which(bin).or_else(|| known.iter().map(|p| expand(p)).find(|p| p.is_file()))
}

/// A known location, with `%VAR%` (Windows) or a leading `~` filled in.
fn expand(p: &str) -> PathBuf {
    let mut s = p.to_string();
    while let Some(start) = s.find('%') {
        let Some(len) = s[start + 1..].find('%') else { break };
        let var = &s[start + 1..start + 1 + len];
        let value = std::env::var(var).unwrap_or_default();
        s.replace_range(start..start + len + 2, &value);
    }
    if let Some(rest) = s.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(s)
}

/// What a tool printed when it failed: its error output, else its output.
pub struct Failure {
    pub stdout: String,
    pub stderr: String,
}

/// Run `program` with `args`, writing `stdin` to it, and return its output.
pub fn run(program: &PathBuf, args: &[&str], env: &[(&str, &str)], stdin: &[u8]) -> Result<String, Failure> {
    run_bytes(program, args, env, stdin).map(|out| String::from_utf8_lossy(&out).into_owned())
}

/// [`run`], for output that isn't text (an image).
pub fn run_bytes(program: &PathBuf, args: &[&str], env: &[(&str, &str)], stdin: &[u8]) -> Result<Vec<u8>, Failure> {
    let fail = |msg: String| Failure { stdout: String::new(), stderr: msg };
    let mut cmd = Command::new(program);
    cmd.args(args)
        .envs(env.iter().copied())
        .env("NO_COLOR", "1")
        .env("CLICOLOR", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| fail(format!("Couldn't start {}: {e}", program.display())))?;
    // Read both pipes as the tool writes, or a long answer would fill one and stall it. They send what
    // they read, so a pipe that a stuck child of the tool keeps open can't hold this call up.
    let pipe = |r: Option<Box<dyn Read + Send>>| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut buf);
            }
            let _ = tx.send(buf);
        });
        rx
    };
    let out = pipe(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = pipe(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    // Write the request on a thread too: a tool that never reads it mustn't keep the time limit from starting.
    if let Some(mut input) = child.stdin.take() {
        let stdin = stdin.to_vec();
        std::thread::spawn(move || {
            let _ = input.write_all(&stdin);
        });
    }
    let deadline = Instant::now() + TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    // Once the tool has exited its output is all there; wait a little for the readers, not forever.
    let read = |rx: mpsc::Receiver<Vec<u8>>| rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    let (stdout, stderr) = (read(out), read(err));
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    match status {
        Some(s) if s.success() => Ok(stdout),
        Some(_) => Err(Failure { stdout: text(stdout), stderr: text(stderr) }),
        None => Err(fail(format!("{} took too long to answer.", program.display()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_known_locations() {
        // SAFETY: tests that read this variable don't run alongside this one.
        unsafe { std::env::set_var("GYTTRIUM_TEST_DIR", "/opt/x") };
        assert_eq!(expand("%GYTTRIUM_TEST_DIR%/bin/gh"), PathBuf::from("/opt/x/bin/gh"));
        assert_eq!(expand("/usr/bin/gh"), PathBuf::from("/usr/bin/gh"));
    }

    #[cfg(unix)]
    #[test]
    fn runs_with_stdin_and_reports_failure() {
        let sh = PathBuf::from("/bin/sh");
        assert_eq!(run(&sh, &["-c", "cat"], &[], b"hello").ok().as_deref(), Some("hello"));
        let f = run(&sh, &["-c", "echo out; echo bad >&2; exit 3"], &[], b"").err().unwrap();
        assert_eq!((f.stdout.trim(), f.stderr.trim()), ("out", "bad"));
    }
}
