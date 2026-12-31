//! The volume this computer's speaker was left at, for the next start.
//!
//! It changes with every step of the wheel, so it is kept apart from the
//! configuration, which only the settings write.
use std::path::{Path, PathBuf};

fn directory() -> Option<PathBuf> {
    // The specification has relative paths ignored.
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    absolute("XDG_STATE_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/state")))
        .map(|base| base.join("ma-tui"))
}

fn file(dir: &Path, player_id: &str) -> PathBuf {
    dir.join(format!("volume-{}", crate::single::file_name(player_id)))
}

/// What was saved for this speaker, if it makes sense.
pub fn load_in(dir: &Path, player_id: &str) -> Option<u8> {
    let text = std::fs::read_to_string(file(dir, player_id)).ok()?;
    text.trim().parse().ok().filter(|volume| *volume <= 100)
}

pub fn save_in(dir: &Path, player_id: &str, volume: u8) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    // Replaced in one step, so that a crash cannot leave half a number.
    let path = file(dir, player_id);
    let new = path.with_extension("new");
    std::fs::write(&new, format!("{volume}\n"))?;
    std::fs::rename(new, path)
}

pub fn load(player_id: &str) -> Option<u8> {
    load_in(&directory()?, player_id)
}

/// Forgetting the volume is no reason to bother anyone, so failing is silent.
pub fn save(player_id: &str, volume: u8) {
    if let Some(dir) = directory() {
        let _ = save_in(&dir, player_id, volume);
    }
}
