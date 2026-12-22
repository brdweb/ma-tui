//! The selected speaker's sleep timer, as the server reports it.
//!
//! The server owns the timer. MA-TUI only shows `sleep_timer_expires_at`, a
//! Unix time on the server's clock, against this computer's clock.
use crate::ui::{App, PlayerView};

/// What stops playback, from the player's `sleep_timer_mode` (2.11). A 2.10.x
/// server has timed sleep only and sends no mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Duration,
    EndOfItem,
    EndOfChapter,
    /// Set, but in a way this version does not know.
    Other,
}

fn timer(player: &PlayerView) -> Option<(Mode, Option<f64>)> {
    let expires = player.details["sleep_timer_expires_at"]
        .as_f64()
        .filter(|at| at.is_finite());
    let mode = match player.details["sleep_timer_mode"].as_str() {
        Some("duration") => Mode::Duration,
        Some("end_of_item") => Mode::EndOfItem,
        Some("end_of_chapter") => Mode::EndOfChapter,
        Some(_) => Mode::Other,
        None if expires.is_some() => Mode::Duration,
        None => return None,
    };
    Some((mode, expires))
}

/// Whether this server can stop at the end of an item or chapter. It then
/// always sends the field, as null when no timer runs.
pub fn stops_at_ends(player: &PlayerView) -> bool {
    player.details.get("sleep_timer_mode").is_some()
}

/// The timer that will stop the selected speaker, for Now Playing. A grouped
/// speaker's timer is kept on the player leading it.
///
/// `now` is Unix time in seconds. A timed sleep that has run out is not shown.
/// The other modes have no time while playback is paused.
pub fn label(app: &App, now: f64) -> Option<String> {
    let find = |id: Option<&str>| app.players.iter().find(|p| Some(p.id.as_str()) == id);
    let selected = find(app.selected_id.as_deref()).filter(|_| app.connected)?;
    let (mode, expires) = timer(selected).or_else(|| {
        ["synced_to", "active_group"]
            .into_iter()
            .find_map(|leader| timer(find(selected.details[leader].as_str())?))
    })?;
    let left = expires
        .map(|at| (at - now).ceil())
        .filter(|left| *left > 0.0)
        .map(crate::ui::duration);
    let name = match mode {
        Mode::Duration => return left.map(|left| format!("SLEEP {left}")),
        Mode::EndOfItem => "SLEEP AT END OF ITEM",
        Mode::EndOfChapter => "SLEEP AT CHAPTER END",
        Mode::Other => "SLEEP TIMER",
    };
    Some(match left {
        Some(left) => format!("{name} {left}"),
        None => name.into(),
    })
}
