//! Editing an editable library playlist from its page: remove a track, or
//! move one up or down.
//!
//! The server changes a playlist by position. An edit therefore uses the
//! position the server gave the track, never its row, and names the track's
//! URI so that a playlist changed meanwhile is not edited in the wrong place.

use crate::{
    api::ApiClient,
    controls::{Entry, Menu},
    music::{Media, Page, Target},
    ui::{Action, App},
};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

/// The API schema of stable 2.11, which can move a track and which checks the
/// URI at a position itself.
pub const SCHEMA: u32 = 133;

/// A change to one track of a playlist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Remove,
    /// The position the track ends up at.
    MoveTo(u64),
}

/// What a key or menu entry asks for, before it is known to be possible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Remove,
    Up,
    Down,
}

impl Page {
    /// The library id of the playlist this page can edit.
    pub fn editable_playlist(&self) -> Option<&str> {
        match &self.target {
            Target::Playlist { id, provider } if self.editable && provider == "library" => Some(id),
            _ => None,
        }
    }
}

/// The edit for the track in `row` of the page, or why there is none.
pub fn edit(app: &App, row: usize, step: Step) -> Result<Action, &'static str> {
    let page = &app.music.page;
    let playlist_id = page
        .editable_playlist()
        .ok_or("Open an editable playlist to change its tracks")?;
    if app.music.editing || app.music.loading {
        return Err("The last change has not finished yet; try again in a moment");
    }
    let position = |row: Option<usize>| page.items.get(row?)?.position;
    let media = page.items.get(row).ok_or("No track is highlighted")?;
    let from = position(Some(row))
        .filter(|_| !media.uri.is_empty())
        .ok_or("Music Assistant gave no position for this track")?;
    if step != Step::Remove && app.schema.is_none_or(|schema| schema < SCHEMA) {
        return Err("Moving a playlist's tracks needs Music Assistant 2.11");
    }
    let change = match step {
        Step::Remove => Change::Remove,
        // The neighbour's position, because a track the server left out of
        // the listing still holds one.
        Step::Up => Change::MoveTo(position(row.checked_sub(1)).ok_or("Already the first track")?),
        Step::Down => Change::MoveTo(position(Some(row + 1)).ok_or("Already the last track")?),
    };
    Ok(Action::EditPlaylist {
        playlist_id: playlist_id.to_owned(),
        position: from,
        uri: media.uri.clone(),
        change,
    })
}

fn question(media: &Media, action: Action) -> Action {
    Action::Confirm {
        title: format!("Remove {} from this playlist?", media.title),
        yes: "Remove it".into(),
        action: Box::new(action),
    }
}

/// A key on the page: move at once, but ask before removing.
pub fn key(app: &mut App, step: Step) -> Action {
    let row = app.music.page.cursor;
    match edit(app, row, step) {
        Ok(action) if step == Step::Remove => {
            let player = app.selected_id.clone();
            let question = question(&app.music.page.items[row], action);
            app.menu = Menu::ask(player, String::new(), question);
            Action::None
        }
        Ok(action) => {
            app.music.edit_sent(&action);
            action
        }
        Err(reason) => {
            app.status = reason.into();
            Action::None
        }
    }
}

/// The entries for a track's menu, only those that can work.
pub fn entries(app: &App, media: &Media) -> Vec<Entry> {
    let Some(row) = app.music.page.items.iter().position(|item| item == media) else {
        return Vec::new();
    };
    [
        ("Move up", Step::Up),
        ("Move down", Step::Down),
        ("Remove from this playlist…", Step::Remove),
    ]
    .into_iter()
    .filter_map(|(label, step)| {
        let action = edit(app, row, step).ok()?;
        Some(Entry {
            section: "This playlist",
            label: label.into(),
            action: if step == Step::Remove {
                question(media, action)
            } else {
                action
            },
        })
    })
    .collect()
}

/// An edit in the offline demo, which changes only the page.
pub fn demo_edit(app: &mut App, position: u64, change: Change) {
    app.music.edit_answered("", false);
    let page = &mut app.music.page;
    let place = |at: u64| (at as usize).saturating_sub(1);
    if place(position) >= page.items.len() {
        return;
    }
    let media = page.items.remove(place(position));
    if let Change::MoveTo(to) = change {
        page.cursor = place(to).min(page.items.len());
        page.items.insert(page.cursor, media);
    }
    page.cursor = page.cursor.min(page.items.len().saturating_sub(1));
    for (item, position) in page.items.iter_mut().zip(1..) {
        item.position = Some(position);
    }
    app.status = "Offline demo: changed on this page only".into();
}

impl ApiClient {
    /// Change one track of a library playlist, and wait until it is done.
    pub async fn edit_playlist(
        &self,
        playlist_id: &str,
        position: u64,
        uri: &str,
        change: Change,
    ) -> Result<()> {
        let refused = |error: anyhow::Error| {
            anyhow!("{error}; the playlist may have changed, or its provider cannot do this")
        };
        match change {
            Change::MoveTo(to) => {
                self.command(
                    "music/playlists/move_playlist_track",
                    json!({"db_playlist_id":playlist_id,"from_position":position,
                           "to_position":to,"uri":uri}),
                )
                .await
                .map_err(refused)?;
                Ok(())
            }
            Change::Remove => {
                // 2.10 removes whatever is at the position, so look first.
                if !self.schema_at_least(SCHEMA) {
                    let tracks = self
                        .command(
                            "music/playlists/playlist_tracks",
                            json!({"item_id":playlist_id,
                                   "provider_instance_id_or_domain":"library",
                                   "force_refresh":true}),
                        )
                        .await?;
                    let holds = tracks
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|track| track["position"] == position && track["uri"] == uri);
                    if !holds {
                        return Err(anyhow!("the playlist changed since it was listed"));
                    }
                }
                let task = self
                    .command(
                        "music/playlists/remove_playlist_tracks",
                        json!({"db_playlist_id":playlist_id,
                               "positions_to_remove":[position],"uris":[uri]}),
                    )
                    .await
                    .map_err(refused)?;
                self.finished(task).await
            }
        }
    }

    /// Wait for a background task, for as long as a person would.
    async fn finished(&self, mut task: Value) -> Result<()> {
        let id = task["id"].as_str().unwrap_or_default().to_owned();
        for _ in 0..40 {
            match task["status"].as_str() {
                Some("pending" | "running") => {}
                Some("failed" | "cancelled") => {
                    return Err(anyhow!("Music Assistant could not change the playlist"))
                }
                _ => return Ok(()),
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            // Not every user may read tasks. The change is then only given a
            // moment before the page is read again.
            task = match self.command("tasks/get", json!({"task_id":id})).await {
                Ok(task) => task,
                Err(_) => {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    return Ok(());
                }
            };
        }
        Err(anyhow!(
            "Music Assistant is still changing the playlist; press r to look again"
        ))
    }
}
