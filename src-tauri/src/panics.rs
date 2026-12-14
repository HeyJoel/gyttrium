//! Surviving panics. Release builds unwind rather than abort, so a panic fails
//! only what it happened in: `blocking` (lib.rs) turns one in a command into an
//! error. This module keeps the rest of the app working afterwards.
//!
//! - `Lock::locked` takes a mutex even if a panic poisoned it. What a mutex
//!   guards here is a cache or a slot, never something half-updated that a
//!   later caller could trip over, so the value is still good to use.
//! - `install` reports a panic outside a command (a watcher thread, say) to the
//!   page as `internal-error`, since nothing else would: that thread just ends.

use std::any::Any;
use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter};

pub trait Lock<T> {
    /// `lock()`, but carrying on after a panic in another holder.
    fn locked(&self) -> MutexGuard<'_, T>;
}

impl<T> Lock<T> for Mutex<T> {
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

thread_local! {
    /// Set while a command's work runs: its panic comes back to the page as the command's error.
    static IN_COMMAND: Cell<bool> = const { Cell::new(false) };
}

/// Run a command's work, whose panic the command reports itself.
pub fn in_command<T>(f: impl FnOnce() -> T) -> T {
    // Blocking threads are reused, so clear the flag even when `f` panics.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            IN_COMMAND.set(false);
        }
    }
    IN_COMMAND.set(true);
    let _reset = Reset;
    f()
}

/// A panic's message, from its payload.
pub fn message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown error".into())
}

/// The text shown for a panic.
pub fn describe(payload: &(dyn Any + Send)) -> String {
    format!("Something went wrong inside Gyttrium (internal error: {}).", message(payload))
}

/// Keep the default hook (it prints the details to stderr), and tell the page about panics outside commands.
pub fn install(app: AppHandle) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        if !IN_COMMAND.get() {
            let text = format!("{} Restart it if something stops updating.", describe(info.payload()));
            let _ = app.emit("internal-error", text);
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_poisoned_lock_still_opens() {
        let m = std::sync::Arc::new(Mutex::new(1));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _g = m2.lock().unwrap();
            panic!("while holding it");
        })
        .join();
        assert!(m.lock().is_err(), "the panic poisoned it");
        *m.locked() += 1;
        assert_eq!(*m.locked(), 2);
    }

    #[test]
    fn the_command_flag_is_cleared_after_a_panic() {
        let r = std::panic::catch_unwind(|| in_command(|| panic!("x")));
        assert!(r.is_err());
        assert!(!IN_COMMAND.get());
        assert!(in_command(|| IN_COMMAND.get()));
    }
}
