//! Bookmarks in the playing audiobook or podcast episode (Music Assistant
//! 2.11).
//!
//! The server keeps them per user and per copy of an item, so everything here
//! names the exact copy that is playing: a position in one provider's file
//! need not be the same place in another's.

use crate::{
    controls::{Entry, Menu, Prompt, PromptTarget, BOOKMARKS},
    ui::{Action, App},
};
use serde_json::Value;

/// The API schema of stable 2.11, which has the bookmark commands.
pub const SCHEMA: u32 = 133;
/// Most bookmarks listed.
const COUNT_LIMIT: usize = 500;
/// Longest name shown or stored, in characters.
pub const NAME_LIMIT: usize = 200;

/// One provider's copy of an audiobook or episode.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub media_type: String,
    /// The provider instance, not its domain.
    pub provider: String,
    pub item_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bookmark {
    /// Seconds from the start. Removing needs the exact value back.
    pub start: f64,
    pub name: String,
}

/// The copy the queue is playing, when its kind can have bookmarks. Only the
/// stream details name the copy; the queue item may be the library's.
pub fn playing(queue: &Value) -> Option<Copy> {
    let stream = &queue["current_item"]["streamdetails"];
    let text = |key: &str| {
        stream[key]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    Some(Copy {
        media_type: text("media_type")
            .filter(|kind| matches!(kind.as_str(), "audiobook" | "podcast_episode"))?,
        provider: text("provider")?,
        item_id: text("item_id")?,
    })
}

/// The bookmarks of `copy` in a `music/bookmarks` answer, which holds those of
/// every copy of an audiobook.
pub fn parse(value: &Value, copy: &Copy) -> Vec<Bookmark> {
    let mut found: Vec<Bookmark> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| {
            entry["provider_instance"] == copy.provider.as_str()
                && entry["item_id"] == copy.item_id.as_str()
        })
        .filter_map(|entry| {
            Some(Bookmark {
                start: entry["start"]
                    .as_f64()
                    .filter(|start| start.is_finite() && *start >= 0.0)?,
                name: crate::text::plain(entry["name"].as_str().unwrap_or_default(), NAME_LIMIT)
                    .replace('\n', " "),
            })
        })
        .collect();
    found.sort_by(|a, b| a.start.total_cmp(&b.start));
    found.truncate(COUNT_LIMIT);
    found
}

/// The entries for the playback controls, if this server and item can have
/// bookmarks.
pub fn entries(app: &App) -> Vec<Entry> {
    let supported = app.schema.is_some_and(|schema| schema >= SCHEMA);
    let Some(copy) = playing(&app.queue_details).filter(|_| supported) else {
        return Vec::new();
    };
    let start = app.elapsed.max(0.0).floor();
    let at = crate::ui::duration(start);
    vec![
        Entry {
            section: BOOKMARKS,
            label: format!("Bookmark this position ({at})…"),
            action: Action::Prompt(Prompt {
                label: format!("Name for the bookmark at {at} (optional)"),
                target: PromptTarget::Bookmark {
                    copy: copy.clone(),
                    start,
                },
                kind: crate::controls::InputKind::Text,
                value: String::new(),
            }),
        },
        Entry {
            section: BOOKMARKS,
            label: "Show bookmarks…".into(),
            action: Action::LoadBookmarks {
                uri: crate::chapters::playing_uri(&app.queue_details).into(),
                copy,
            },
        },
    ]
}

/// The list of one item's bookmarks: jump to one, or remove one.
pub fn menu(app: &App, uri: &str, copy: &Copy, bookmarks: &[Bookmark]) -> Menu {
    let label = |bookmark: &Bookmark| {
        let at = crate::ui::duration(bookmark.start);
        if bookmark.name.is_empty() || bookmark.name == at {
            at
        } else {
            format!("{at} · {}", bookmark.name)
        }
    };
    let jumps = bookmarks.iter().map(|bookmark| Entry {
        section: BOOKMARKS,
        label: label(bookmark),
        action: Action::Seek(bookmark.start.floor()),
    });
    let removals = bookmarks.iter().map(|bookmark| Entry {
        section: "Remove a bookmark",
        label: format!("Remove {}…", label(bookmark)),
        action: Action::Confirm {
            title: format!("Remove bookmark {}?", label(bookmark)),
            yes: "Remove it".into(),
            action: Box::new(Action::RemoveBookmark {
                copy: copy.clone(),
                start: bookmark.start,
            }),
        },
    });
    Menu {
        player: app.selected_id.clone(),
        title: "Bookmarks".into(),
        entries: jumps.chain(removals).collect(),
        cursor: 0,
        prompt: None,
        error: String::new(),
        filter: String::new(),
        filtering: false,
        item: uri.into(),
    }
}
