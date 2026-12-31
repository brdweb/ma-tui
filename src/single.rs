//! One copy of MA-TUI at a time is this computer's speaker.
//!
//! Music Assistant keeps one connection per speaker, so two copies with the
//! same identity throw each other out for as long as both run. The lock is the
//! kernel's: it goes with the process, however that ends.
use std::{
    ffi::OsString,
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    time::Duration,
};

/// Being the speaker, until dropped.
pub struct Claim {
    _lock: Option<File>,
}

/// A speaker's id as part of a file name, whatever is in it.
pub(crate) fn file_name(player_id: &str) -> String {
    player_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(100)
        .collect()
}

fn path(dir: &Path, player_id: &str) -> PathBuf {
    dir.join(format!("ma-tui-{}.lock", file_name(player_id)))
}

/// `None` when another copy is that speaker. Where there is no telling, because
/// the file cannot be made, this one is.
pub fn claim_in(dir: &Path, player_id: &str) -> Option<Claim> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path(dir, player_id));
    let Ok(file) = file else {
        return Some(Claim { _lock: None });
    };
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        _ => Some(Claim { _lock: Some(file) }),
    }
}

/// `claim_in` where the locks of this user are.
pub fn try_claim(player_id: &str) -> Option<Claim> {
    // Private to the user. Anywhere shared, others could take the lock.
    match runtime_dir(|name| std::env::var_os(name)) {
        Some(dir) => claim_in(&dir, player_id),
        None => Some(Claim { _lock: None }),
    }
}

/// Where running copies find each other's locks. Every instance of a Flatpak has
/// a runtime directory of its own, in which only the one named here is shared.
pub fn runtime_dir(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let given = |name| var(name).filter(|value| !value.is_empty());
    let dir = PathBuf::from(given("XDG_RUNTIME_DIR")?);
    Some(match given("FLATPAK_ID") {
        Some(id) => dir.join("app").join(id),
        None => dir,
    })
}

/// Like `try_claim`, but gives a copy that is just quitting time to finish.
pub async fn claim(player_id: &str) -> Option<Claim> {
    for _ in 0..10 {
        if let Some(claim) = try_claim(player_id) {
            return Some(claim);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    None
}
