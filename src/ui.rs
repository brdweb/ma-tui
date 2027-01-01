use std::collections::HashSet;

use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Gauge, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::mouse::{Pane, Spot};
use crate::theme::Palette;

/// Shown while an answer is slow to come.
pub(crate) const PENDING: &str = "Command pending…";

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    None,
    OpenSettings,
    SaveSettings,
    CloseSettings,
    Command(crate::controls::Command),
    Prompt(crate::controls::Prompt),
    Quit,
    Refresh,
    Select(String),
    Search(String),
    Browse {
        generation: u64,
        target: crate::music::Target,
    },
    /// Open something an item names, such as its album. The interface turns it
    /// into a `Browse`, so it never reaches the server as it is.
    Open(crate::music::Link),
    Toggle,
    Next,
    Previous,
    /// Absolute position in seconds, resolved by the interface.
    Seek(f64),
    Play(String),
    /// Replace the queue with these track URIs in their displayed order.
    PlayMany(Vec<String>),
    /// Read one folder and replace the queue with its immediate playable children.
    PlayFolder(crate::music::Target),
    Enqueue(String),
    /// Append these track URIs in their displayed order.
    EnqueueMany(Vec<String>),
    /// Read one folder and append its immediate playable children.
    EnqueueFolder(crate::music::Target),
    PlayNext(String),
    /// Replace the queue with an album or playlist, starting at one of its items.
    PlayFrom {
        collection: String,
        start: String,
    },
    /// Mark a library item played or unplayed. Carries the item's identity
    /// because Music Assistant names the item itself, not a URI. This is a
    /// library edit, so it needs no speaker.
    MarkPlayed {
        item: serde_json::Value,
        played: bool,
    },
    /// Favourite or unfavourite an item. Adding names the item by URI;
    /// removing needs its library id, which is known only for library rows.
    /// A library edit, so it needs no speaker.
    Favorite {
        uri: String,
        media_type: String,
        library_id: Option<String>,
        favorite: bool,
    },
    /// Save a provider item into the library. A library edit.
    AddToLibrary {
        uri: String,
    },
    /// Replace the queue with a radio station seeded from an item.
    StartRadio(String),
    /// Read the playlists this user can add to, for the playlist picker.
    LoadPlaylists {
        uri: String,
    },
    /// Append one item to an editable library playlist.
    AddToPlaylist {
        playlist_id: String,
        uri: String,
    },
    /// Create a library playlist, seeded with one item when given.
    CreatePlaylist {
        name: String,
        uri: Option<String>,
    },
    /// Read the full item behind the open details pane.
    LoadDetails {
        uri: String,
        title: String,
    },
    /// Read an episode's transcript for the open details pane.
    LoadTranscript {
        uri: String,
        item_id: String,
        provider: String,
    },
    /// Read a track's lyrics for the open details pane.
    LoadLyrics {
        uri: String,
        title: String,
    },
    /// Read an audiobook's chapters, for the chapter picker.
    LoadChapters {
        uri: String,
    },
    /// Read the playing copy's bookmarks, for the bookmark list.
    LoadBookmarks {
        uri: String,
        copy: crate::bookmarks::Copy,
    },
    /// Save a bookmark in one copy of an item.
    SetBookmark {
        copy: crate::bookmarks::Copy,
        start: f64,
        name: String,
    },
    RemoveBookmark {
        copy: crate::bookmarks::Copy,
        start: f64,
    },
    /// Remove or move the track a library playlist has at `position`.
    EditPlaylist {
        playlist_id: String,
        position: u64,
        uri: String,
        change: crate::playlists::Change,
    },
    /// Ask before doing `action`, in a menu whose first entry does nothing.
    Confirm {
        title: String,
        yes: String,
        action: Box<Action>,
    },
    /// Open the interactive custom pane layout editor.
    OpenLayoutEditor,
    /// Persist a custom pane layout created in the interactive layout editor.
    SaveLayout(crate::layout::LayoutNode),
    /// Replace the queue with an audiobook, starting at the chapter the
    /// server numbers `chapter`.
    PlayChapter {
        uri: String,
        chapter: u64,
    },
}

impl Action {
    /// Whether this is aimed at a speaker. A library edit is not: it changes
    /// what the server stores, so it stands on its own.
    pub fn needs_player(&self) -> bool {
        if let Action::Confirm { action, .. } = self {
            return action.needs_player();
        }
        !matches!(
            self,
            Action::MarkPlayed { .. }
                | Action::Favorite { .. }
                | Action::AddToLibrary { .. }
                | Action::LoadPlaylists { .. }
                | Action::AddToPlaylist { .. }
                | Action::CreatePlaylist { .. }
                | Action::LoadChapters { .. }
                | Action::LoadBookmarks { .. }
                | Action::SetBookmark { .. }
                | Action::RemoveBookmark { .. }
                | Action::EditPlaylist { .. }
                | Action::LoadDetails { .. }
                | Action::LoadTranscript { .. }
                | Action::LoadLyrics { .. }
                | Action::Open(_)
                | Action::OpenLayoutEditor
                | Action::SaveLayout(_)
        )
    }
}

impl App {
    /// A queue mode change for the displayed queue. Dynamic queues report no
    /// shuffle or repeat state, so the key says so rather than guessing.
    fn queue_mode(&mut self, name: &'static str, args: serde_json::Value) -> Action {
        if self.queue_id.is_empty() {
            self.status = "No active queue for this player yet".into();
            return Action::None;
        }
        if self.queue_details["is_dynamic"] == true {
            self.status = "A dynamic queue has no shuffle or repeat setting".into();
            return Action::None;
        }
        Action::Command(crate::controls::Command::Queue {
            id: self.queue_id.clone(),
            name,
            args,
        })
    }

    /// Show the page that `open` opens. Going back from it leads to the search
    /// results if those are what it covers.
    fn open_page(&mut self, open: impl FnOnce(&mut crate::music::Browser) -> Action) -> Action {
        let from_results = self.content == Focus::Search;
        if from_results {
            self.music.close_results();
        }
        let action = open(&mut self.music);
        self.music.page.from_results = from_results;
        self.focus = Focus::Music;
        self.content = Focus::Music;
        action
    }

    /// Go back one page.
    pub(crate) fn leave_page(&mut self) {
        let to_results = self.music.page.from_results;
        self.music.back();
        if to_results {
            self.focus = Focus::Search;
            self.content = Focus::Search;
        }
    }

    /// Seek relative to the position already on screen, so repeated presses
    /// accumulate without a queue request each time. The next poll corrects it.
    fn seek(&mut self, delta: f64) -> Action {
        if !self.duration.is_finite() || self.duration <= 0.0 || !self.elapsed.is_finite() {
            self.status = "This item has no seekable duration".into();
            return Action::None;
        }
        self.seek_to(self.elapsed + delta)
    }

    /// Move to the previous or next chapter of the playing item, from the
    /// position on screen, through the same seek as the arrow keys.
    fn chapter(&mut self, forward: bool) -> Action {
        let chapters = self.chapters.current(&self.queue_details);
        if chapters.is_empty() {
            self.status = "This item has no chapters".into();
            return Action::None;
        }
        let target = if forward {
            crate::chapters::next(chapters, self.elapsed)
        } else {
            crate::chapters::previous(chapters, self.elapsed)
        };
        match target {
            Some(position) => self.seek_to(position),
            None => {
                self.status = "Already in the last chapter".into();
                Action::None
            }
        }
    }

    /// Seek to an absolute position, shown at once and corrected by the next
    /// snapshot.
    pub fn seek_to(&mut self, position: f64) -> Action {
        if !position.is_finite() {
            return Action::None;
        }
        let position = if self.duration.is_finite() && self.duration > 0.0 {
            position.clamp(0.0, self.duration)
        } else {
            position.max(0.0)
        };
        let now = std::time::Instant::now();
        self.elapsed = position;
        self.elapsed_at = Some(now);
        self.held = None;
        self.sought = Some(Sought {
            when: now,
            refused: None,
        });
        Action::Seek(position)
    }

    /// Take the position the server gives, which was right at `at`. Just after
    /// a seek it can still be the one from before it, or that of a player that
    /// starts over; going there and back would be seen.
    pub fn take_position(&mut self, elapsed: f64, at: std::time::Instant) {
        const NEAR: f64 = 2.5;
        if let Some(sought) = &mut self.sought {
            if (elapsed + at.elapsed().as_secs_f64() - self.elapsed).abs() > NEAR {
                // From before the seek it says nothing about it.
                if at >= sought.when {
                    sought.refused = Some((elapsed, at));
                }
                return;
            }
            sought.refused = None;
        } else if self.playing_now()
            && self.queue_details["current_item"].is_object()
            && elapsed < STARTING
            && self.elapsed - elapsed - at.elapsed().as_secs_f64() > NEAR
            && self.queue_details["repeat_mode"] != "one"
        {
            // The server starts to count before it says that another track
            // plays. Until then this would show the one before from its top.
            let since = self
                .held
                .map_or_else(std::time::Instant::now, |held| held.since);
            self.held = Some(Held { since, elapsed, at });
            return;
        }
        self.held = None;
        self.elapsed = elapsed;
        self.elapsed_at = Some(at);
    }

    /// Another item plays: what was known of the position is over.
    pub fn forget_position(&mut self) {
        self.elapsed = 0.0;
        self.sought = None;
        self.held = None;
        self.skipped = None;
    }

    /// Believe that the same track started over once no other one followed.
    /// Returns whether that changed anything.
    pub fn expire_held(&mut self, now: std::time::Instant) -> bool {
        // Loading what was skipped to can take the server a while.
        let skipped = self.skipped.is_some_and(|at| {
            now.saturating_duration_since(at) < std::time::Duration::from_secs(10)
        });
        let over = |held: &mut Held| now.saturating_duration_since(held.since).as_secs() >= 3;
        if skipped {
            return false;
        }
        let Some(held) = self.held.take_if(over) else {
            return false;
        };
        self.elapsed = held.elapsed;
        self.elapsed_at = Some(held.at);
        true
    }

    /// Believe the server again some time after a seek, also if that did not
    /// lead where it should. Returns whether that changed anything.
    pub fn expire_seek(&mut self, now: std::time::Instant) -> bool {
        const SETTLED: std::time::Duration = std::time::Duration::from_secs(2);
        let settled = |sought: &mut Sought| now.saturating_duration_since(sought.when) >= SETTLED;
        let Some((elapsed, at)) = self.sought.take_if(settled).and_then(|old| old.refused) else {
            return false;
        };
        self.elapsed = elapsed;
        self.elapsed_at = Some(at);
        true
    }

    /// Whether the selected speaker reports that it is playing.
    fn playing(&self) -> bool {
        self.players.iter().any(|p| {
            Some(&p.id) == self.selected_id.as_ref() && p.available && p.state == "playing"
        })
    }

    /// Whether the selected speaker or its queue reports that it is playing.
    fn playing_now(&self) -> bool {
        self.playing() || self.queue_details["state"] == "playing"
    }

    /// The displayed position at `now`, carrying it forward while playing.
    pub fn position_at(&self, now: std::time::Instant) -> f64 {
        let Some(anchor) = self.elapsed_at else {
            return self.elapsed;
        };
        if self.held.is_some() || !self.playing_now() || !self.elapsed.is_finite() {
            return self.elapsed;
        }
        let elapsed = self.elapsed + now.saturating_duration_since(anchor).as_secs_f64();
        if self.duration.is_finite() && self.duration > 0.0 {
            elapsed.min(self.duration)
        } else {
            elapsed
        }
    }

    /// Carry the displayed position forward between server snapshots, which
    /// arrive far too rarely to animate a progress bar. Every snapshot replaces
    /// the value outright, so this is a display estimate and drift cannot
    /// accumulate across polls.
    pub fn advance(&mut self, now: std::time::Instant) {
        if self.elapsed_at.is_none() {
            return;
        }
        self.elapsed = self.position_at(now);
        self.elapsed_at = Some(now);
    }

    /// Clear a routine notice once it has been shown for a while, and say so
    /// when an answer is slow to come. Errors, a lost connection and work in
    /// progress stay until something replaces them.
    /// Returns whether what is on screen changes.
    pub fn expire_notice(&mut self, now: std::time::Instant) -> bool {
        const SHOWN: std::time::Duration = std::time::Duration::from_secs(5);
        const SLOW: std::time::Duration = std::time::Duration::from_secs(1);
        const ROUTINE: [&str; 15] = [
            "Added to ",
            "Bookmark removed",
            "Bookmark saved",
            "Marked as ",
            "Playing next",
            "Playlist created",
            "Queue saved as a playlist",
            "Radio started",
            "Removed from favourites",
            "Settings saved",
            "Connected ·",
            "Browsing music ·",
            "Search complete ·",
            "Removed from the playlist",
            "Moved in the playlist",
        ];
        if self.status.is_empty()
            && self
                .pending
                .is_some_and(|since| now.saturating_duration_since(since) >= SLOW)
        {
            self.status = PENDING.into();
            return true;
        }
        if !ROUTINE.iter().any(|start| self.status.starts_with(start)) {
            self.notice = None;
            return false;
        }
        match &self.notice {
            Some((text, since)) if *text == self.status => {
                if now.saturating_duration_since(*since) < SHOWN {
                    return false;
                }
                self.status.clear();
                self.notice = None;
                true
            }
            _ => {
                self.notice = Some((self.status.clone(), now));
                false
            }
        }
    }

    /// The search results by kind, in the order they are in.
    pub fn search_panels(&self) -> Vec<std::ops::Range<usize>> {
        if self.results.is_empty() {
            return Vec::new();
        }
        if self.layout == crate::config::Layout::Custom {
            return std::iter::once(0..self.results.len()).collect();
        }
        let mut panels = Vec::new();
        let mut start = 0;
        for same in self.results.chunk_by(|a, b| a.kind() == b.kind()) {
            panels.push(start..start + same.len());
            start += same.len();
        }
        panels
    }

    /// The panel the cursor of the search results is in.
    pub fn search_panel(&self) -> std::ops::Range<usize> {
        self.search_panels()
            .into_iter()
            .find(|panel| panel.contains(&self.search_cursor))
            .unwrap_or_default()
    }

    /// Bring the sleep timer shown up to date. `now` is Unix time in seconds.
    /// Returns whether what is on screen changes.
    pub fn count_down(&mut self, now: f64) -> bool {
        let sleep = crate::sleep::label(self, now);
        let changed = self.sleep != sleep;
        self.sleep = sleep;
        changed
    }

    /// Whether the player has a spectrum: only this computer's own audio does.
    pub fn shows_spectrum(&self) -> bool {
        self.spectrum.is_some() && self.spectrum_style != crate::config::Spectrum::Off
    }

    /// The panes Tab goes through, in order.
    fn stops(&self) -> Vec<Focus> {
        if self.layout == crate::config::Layout::Custom {
            return vec![Focus::Players, Focus::Music, Focus::Queue, Focus::Search];
        }
        let at_home = self.music.page.target == crate::music::Target::Home;
        let searching = self.content == Focus::Search;
        let mut stops = vec![Focus::Players, Focus::Queue];
        // With nothing open the browser is the library, which must neither be
        // there twice nor take the place of the results on the way past.
        if !(at_home && searching) {
            stops.insert(1, Focus::Music);
        }
        if !self.results.is_empty() {
            stops.push(Focus::Search);
        }
        if !at_home || searching {
            stops.push(Focus::Library);
        }
        stops
    }

    /// Whether the queue is shown for its own sake, over any page or results.
    pub fn showing_queue(&self) -> bool {
        self.focus == Focus::Queue || (self.focus == Focus::Players && self.over_queue)
    }

    /// Give the players the keys, and leave the rest of the screen as it is.
    pub(crate) fn focus_players(&mut self) {
        self.over_queue = self.showing_queue();
        self.focus = Focus::Players;
    }

    /// Give the keys back to what is beside the players.
    fn leave_players(&mut self) {
        self.focus = if self.showing_queue() {
            Focus::Queue
        } else {
            self.content
        };
    }

    /// Keep showing the current queue until the next player's arrives, rather
    /// than an empty player for the moment that takes.
    fn leave_queue(&mut self, now: std::time::Instant) {
        // On the way through several players there is still the first to show.
        let mut leaving = self.leaving.take().unwrap_or_else(|| Leaving {
            player: self.selected_id.clone(),
            queue: self.queue.clone(),
            queue_id: self.queue_id.clone(),
            queue_details: self.queue_details.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            elapsed: self.elapsed,
            duration: self.duration,
            since: now,
        });
        leaving.since = now;
        self.leaving = leaving.player.is_some().then_some(leaving);
    }

    /// Stop showing the player before when the new one takes long, as it would
    /// pass for the new one. Returns whether that changed anything.
    pub fn expire_leaving(&mut self, now: std::time::Instant) -> bool {
        const BRIEF: std::time::Duration = std::time::Duration::from_secs(1);
        let expired = self
            .leaving
            .as_ref()
            .is_some_and(|old| now.saturating_duration_since(old.since) >= BRIEF);
        if expired {
            self.leaving = None;
        }
        expired
    }

    /// Exchange what is shown with what the player before showed.
    fn swap_leaving(&mut self) {
        use std::mem::swap;
        if let Some(old) = &mut self.leaving {
            swap(&mut old.queue, &mut self.queue);
            swap(&mut old.queue_id, &mut self.queue_id);
            swap(&mut old.queue_details, &mut self.queue_details);
            swap(&mut old.title, &mut self.title);
            swap(&mut old.artist, &mut self.artist);
            swap(&mut old.elapsed, &mut self.elapsed);
            swap(&mut old.duration, &mut self.duration);
        }
    }

    /// The player that what is drawn belongs to.
    pub(crate) fn shown_player(&self) -> Option<&PlayerView> {
        let id = match &self.leaving {
            Some(old) => old.player.as_ref(),
            None => self.selected_id.as_ref(),
        };
        self.players.iter().find(|p| Some(&p.id) == id)
    }

    /// Why the visualizer has no samples, in terms of the selected speaker.
    /// A remote speaker's audio never reaches this machine.
    fn silence(&self) -> String {
        let selected = self.shown_player();
        let local = selected
            .zip(self.local_endpoint.as_deref())
            .is_some_and(|(p, endpoint)| crate::presentation::matches_endpoint(p, endpoint));
        match selected {
            Some(player) if local => format!(
                "no local audio · this speaker is {}",
                if player.state.is_empty() {
                    "idle"
                } else {
                    player.state.as_str()
                }
            ),
            Some(player) => format!("no local audio · playing on {}", player.name),
            None => "no local audio · select MA-TUI's own speaker".into(),
        }
    }

    /// Take the state of the local speaker. A connection that is back at once is
    /// not worth a message nobody can read. Reports whether anything changed.
    pub fn local_audio(&mut self, line: String, now: std::time::Instant) -> bool {
        const BRIEF: std::time::Duration = std::time::Duration::from_secs(2);
        let state = line.split(" · ").nth(1).unwrap_or_default();
        match state {
            "reconnecting" | "recovering" => {
                let since = *self.audio_lost.get_or_insert(now);
                if now.saturating_duration_since(since) < BRIEF {
                    return false;
                }
            }
            // On the way back, but not there yet.
            "connecting" => {}
            _ => self.audio_lost = None,
        }
        let changed = line != self.audio_status;
        self.audio_status = line;
        changed
    }

    /// Pasted text never becomes shortcuts, field navigation or submission.
    pub fn paste(&mut self, text: &str) {
        if let Some(settings) = &mut self.settings {
            settings.paste(text);
        } else if let Some(menu) = &mut self.menu {
            if let Some(prompt) = &mut menu.prompt {
                if !append_paste(&mut prompt.value, text, 2048) {
                    menu.error = "Paste exceeds this field's 2048-byte limit".into();
                }
            }
        } else if self.music.filtering {
            if !append_paste(&mut self.music.filter_input, text, 128) {
                self.status = "Paste exceeds the filter's 128-byte limit".into();
            }
        } else if self.narrowing {
            self.paste_filter(text);
        } else if self.editing && !append_paste(&mut self.query, text, 256) {
            self.status = "Paste exceeds the search field's 256-byte limit".into();
        }
    }

    /// Take back what was said about a queue, unless something else was since.
    pub(crate) fn forget_queue_error(&mut self) {
        let error = std::mem::take(&mut self.queue_error);
        if !error.is_empty() && self.status == error {
            self.status.clear();
        }
    }

    pub fn key(&mut self, key: crossterm::event::KeyEvent) -> Action {
        use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
        if key.kind == KeyEventKind::Release {
            return Action::None;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Quit;
        }
        if let Some(settings) = &mut self.settings {
            return settings.key(key);
        }
        if let Some(editor) = &mut self.layout_editor {
            match editor.key(key) {
                crate::layout_editor::LayoutEdit::Continue => {
                    self.custom_layout = Some(editor.tree.clone());
                }
                crate::layout_editor::LayoutEdit::Cancel => {
                    let (layout, custom) = editor.restore();
                    self.layout = layout;
                    self.custom_layout = custom;
                    self.layout_editor = None;
                }
                crate::layout_editor::LayoutEdit::Save(tree) => {
                    self.layout = crate::config::Layout::Custom;
                    self.custom_layout = Some(tree.clone());
                    self.layout_editor = None;
                    return Action::SaveLayout(tree);
                }
            }
            return Action::None;
        }
        if self.menu.is_some() {
            let text = self
                .menu
                .as_ref()
                .is_some_and(|menu| menu.prompt.is_some() || menu.filtering);
            let key = if text {
                key
            } else if let Some(key) = self.keys.translate(key, crate::keys::Place::Menu) {
                key
            } else {
                return Action::None;
            };
            return crate::controls::key(self, key);
        }
        if self.details.is_some() {
            let Some(key) = self.keys.translate(key, crate::keys::Place::Details) else {
                return Action::None;
            };
            return crate::details::key(self, key);
        }
        if self.editing || self.music.filtering || self.narrowing {
            return self.act(key);
        }
        let Some(key) = self.keys.translate(key, crate::keys::Place::Panes) else {
            return Action::None;
        };
        self.act(key)
    }

    /// Dispatch a key already in default keybindings (also used by mouse clicks).
    pub(crate) fn act(&mut self, key: crossterm::event::KeyEvent) -> Action {
        use crossterm::event::{KeyCode, KeyModifiers};
        if self.menu.is_some() {
            return crate::controls::key(self, key);
        }
        if self.details.is_some() {
            return crate::details::key(self, key);
        }
        if self.editing {
            match key.code {
                KeyCode::Esc => self.editing = false,
                KeyCode::Enter => {
                    self.editing = false;
                    self.search_cursor = 0;
                    if !self.query.trim().is_empty() {
                        self.search_selection.clear();
                        return Action::Search(self.query.trim().into());
                    }
                }
                KeyCode::Backspace => {
                    self.query.pop();
                }
                // The last search is still there, to be changed or cleared.
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.query.clear();
                }
                KeyCode::Char(c)
                    if !c.is_control()
                        && !key.modifiers.contains(KeyModifiers::CONTROL)
                        && self.query.len() < 256 =>
                {
                    self.query.push(c);
                }
                _ => {}
            }
            return Action::None;
        }
        if !self.music.filtering {
            if let Some(action) = self.filter_key(key) {
                return action;
            }
        }
        if self.focus == Focus::Music {
            if let Some(action) = crate::music::key(self, key) {
                return action;
            }
        }
        if self.focus == Focus::Search {
            if key.code == KeyCode::Char('i') && key.modifiers.is_empty() {
                let Some(media) = self
                    .results
                    .get(self.search_cursor)
                    .and_then(|track| track.media.clone())
                else {
                    return Action::None;
                };
                return crate::details::open(self, &media.uri, &media.title, &media.kind);
            }
            if key.code == KeyCode::Char('x') && key.modifiers.is_empty() {
                if let Some(uri) = self
                    .results
                    .get(self.search_cursor)
                    .and_then(TrackView::playable_track_uri)
                {
                    if !self.search_selection.remove(uri) {
                        self.search_selection.insert(uri.to_owned());
                    }
                }
                return Action::None;
            }
            if key.code == KeyCode::Char('A') && !key.modifiers.contains(KeyModifiers::CONTROL) {
                let mut uris: Vec<String> = Vec::with_capacity(self.search_selection.len());
                for uri in self
                    .results
                    .iter()
                    .filter_map(TrackView::playable_track_uri)
                {
                    if self.search_selection.contains(uri)
                        && !uris.iter().any(|selected| selected.as_str() == uri)
                    {
                        uris.push(uri.to_owned());
                    }
                }
                if uris.is_empty() {
                    self.status = "Select tracks with x first".into();
                    return Action::None;
                }
                let title = format!("{} selected tracks", uris.len());
                return crate::music::queue_choices(
                    self,
                    &title,
                    Action::PlayMany(uris.clone()),
                    Action::EnqueueMany(uris),
                );
            }
        }
        if self.focus == Focus::Search
            && (matches!(
                key.code,
                KeyCode::Enter | KeyCode::Char('P') | KeyCode::Char('a') | KeyCode::Char('N')
            ) || (key.code == KeyCode::Char('f') && key.modifiers.is_empty()))
        {
            let media = self
                .results
                .get(self.search_cursor)
                .and_then(|track| track.media.clone());
            if key.code == KeyCode::Char('f') {
                return media
                    .as_ref()
                    .and_then(|media| media.favorite_action())
                    .unwrap_or_else(|| {
                        self.status = "This item cannot be a favourite".into();
                        Action::None
                    });
            }
            if let Some(media) = media {
                if key.code == KeyCode::Enter {
                    if let Some(target) = media.open.clone() {
                        return self.open_page(|music| music.open(target, &media));
                    }
                    return crate::music::activate(self, &media);
                }
                if key.code == KeyCode::Char('P') {
                    return crate::music::choose(self, &media);
                }
                // Queue shortcuts require a speaker; the full playback menu
                // above may also contain library edits without one.
                if !self.connected
                    || !self
                        .players
                        .iter()
                        .any(|p| Some(&p.id) == self.selected_id.as_ref() && p.available)
                {
                    self.status = "Select an available speaker first".into();
                    return Action::None;
                }
                if key.code == KeyCode::Char('a') {
                    if media.kind == "folder" {
                        if let Some(target) = media.open {
                            return crate::music::queue_choices(
                                self,
                                &media.title,
                                Action::PlayFolder(target.clone()),
                                Action::EnqueueFolder(target),
                            );
                        }
                    } else if matches!(media.kind.as_str(), "album" | "playlist")
                        && media.available
                        && media.playable
                    {
                        return crate::music::queue_choices(
                            self,
                            &media.title,
                            Action::Play(media.uri.clone()),
                            Action::Enqueue(media.uri),
                        );
                    }
                }
                if media.playable && media.available {
                    return if key.code == KeyCode::Char('a') {
                        Action::Enqueue(media.uri)
                    } else {
                        Action::PlayNext(media.uri)
                    };
                }
                self.status = "This item is not available for playback".into();
                return Action::None;
            }
        }
        match key.code {
            KeyCode::Char('q') if self.confirm_quit => {
                self.menu = Some(crate::controls::Menu::quit(self));
                Action::None
            }
            KeyCode::Char('q') => Action::Quit,
            KeyCode::F(3) | KeyCode::Char('b') => {
                // Asking again from the browser leads back to the library home.
                if self.focus == Focus::Music && self.content == Focus::Music {
                    self.music.home();
                }
                self.focus = Focus::Music;
                self.content = Focus::Music;
                Action::None
            }
            KeyCode::F(4) => {
                self.focus = Focus::Queue;
                Action::None
            }
            KeyCode::F(2) => Action::OpenSettings,
            KeyCode::Char('?') | KeyCode::F(1) => {
                self.menu = Some(crate::controls::Menu::new(self));
                Action::None
            }
            KeyCode::Char('/') => {
                self.editing = true;
                self.focus = Focus::Search;
                self.content = Focus::Search;
                Action::None
            }
            KeyCode::Tab | KeyCode::BackTab => {
                // In panes/default layouts, search result panels come before the next pane.
                if self.focus == Focus::Search && self.layout != crate::config::Layout::Custom {
                    let among = self.visible(Focus::Search);
                    let panels: Vec<_> = self
                        .search_panels()
                        .into_iter()
                        .filter(|panel| among.iter().any(|index| panel.contains(index)))
                        .collect();
                    let at = panels.iter().position(|p| p.contains(&self.search_cursor));
                    let to = at.and_then(|at| {
                        if key.code == KeyCode::BackTab {
                            at.checked_sub(1)
                        } else {
                            Some(at + 1)
                        }
                    });
                    if let Some(panel) = to.and_then(|to| panels.get(to)) {
                        if let Some(first) =
                            among.iter().copied().find(|index| panel.contains(index))
                        {
                            self.search_cursor = first;
                            return Action::None;
                        }
                    }
                }
                let stops = self.stops();
                let at = stops.iter().position(|stop| *stop == self.focus);
                let step = if key.code == KeyCode::BackTab {
                    stops.len() - 1
                } else {
                    1
                };
                match stops[(at.unwrap_or(0) + step) % stops.len()] {
                    Focus::Players => self.focus_players(),
                    focus => self.focus = focus,
                }
                // Music and search share the right pane; the queue has its own.
                if matches!(self.focus, Focus::Music | Focus::Search) {
                    self.content = self.focus;
                }
                Action::None
            }
            KeyCode::Esc => {
                match self.focus {
                    // Leave search results for the browser they came from.
                    Focus::Search => {
                        self.focus = Focus::Music;
                        self.content = Focus::Music;
                    }
                    Focus::Music if !self.music.history.is_empty() => self.leave_page(),
                    Focus::Library => self.focus = self.content,
                    Focus::Players => self.leave_players(),
                    _ => {}
                }
                Action::None
            }
            KeyCode::Down
            | KeyCode::Char('j')
            | KeyCode::Up
            | KeyCode::Char('k')
            | KeyCode::PageDown
            | KeyCode::PageUp
            | KeyCode::Home
            | KeyCode::End => {
                self.step(
                    self.focus,
                    match key.code {
                        KeyCode::Home => isize::MIN,
                        KeyCode::End => isize::MAX,
                        KeyCode::PageDown => 10,
                        KeyCode::PageUp => -10,
                        KeyCode::Down | KeyCode::Char('j') => 1,
                        _ => -1,
                    },
                );
                Action::None
            }
            KeyCode::Enter if self.focus == Focus::Library => {
                // Opening something else is what closes the page that was open.
                self.music.home();
                self.focus = Focus::Music;
                self.content = Focus::Music;
                self.key(key)
            }
            KeyCode::Enter if self.focus == Focus::Players && self.connected => {
                if let Some(p) = self.players.get(self.player_cursor).filter(|p| p.available) {
                    let id = p.id.clone();
                    self.leave_queue(std::time::Instant::now());
                    self.selected_id = Some(id.clone());
                    self.queue.clear();
                    self.queue_filter.clear();
                    self.queue_id.clear();
                    self.queue_details = serde_json::Value::Null;
                    self.title = "Loading queue…".into();
                    self.artist.clear();
                    self.forget_position();
                    self.elapsed_at = None;
                    self.duration = 0.0;
                    self.forget_queue_error();
                    // Another speaker is no reason to show anything else.
                    self.leave_players();
                    Action::Select(id)
                } else {
                    Action::None
                }
            }
            KeyCode::Char('r') => Action::Refresh,
            KeyCode::Char('P') if self.focus == Focus::Queue => crate::music::choose_queued(self),
            KeyCode::Char('F') if self.connected => {
                let media = crate::music::Media::parse(
                    &self.queue_details["current_item"]["media_item"],
                    "track",
                );
                media.favorite_action().unwrap_or_else(|| {
                    self.status = "Nothing playing to favourite".into();
                    Action::None
                })
            }
            _ if !self.connected
                || !self
                    .players
                    .iter()
                    .any(|p| Some(&p.id) == self.selected_id.as_ref() && p.available) =>
            {
                Action::None
            }
            KeyCode::Char('c') if self.focus == Focus::Queue && key.modifiers.is_empty() => {
                if self.queue_id.trim().is_empty() {
                    self.status = "No active queue for this player yet".into();
                } else {
                    self.menu = crate::controls::Menu::ask(
                        self.selected_id.clone(),
                        String::new(),
                        Action::Confirm {
                            title: "Clear queue".into(),
                            yes: "Clear queue and stop playback".into(),
                            action: Box::new(Action::Command(crate::controls::Command::Queue {
                                id: self.queue_id.clone(),
                                name: "clear",
                                args: serde_json::json!({}),
                            })),
                        },
                    );
                }
                Action::None
            }
            KeyCode::Char(' ') | KeyCode::Char('p') => Action::Toggle,
            KeyCode::Char('n') | KeyCode::Char('>') | KeyCode::Char('.') => Action::Next,
            KeyCode::Char('<') | KeyCode::Char(',') => Action::Previous,
            KeyCode::Char('(') => self.chapter(false),
            KeyCode::Char(')') => self.chapter(true),
            KeyCode::Char('s') => Action::Command(crate::controls::Command::Player {
                name: "stop",
                args: serde_json::json!({}),
            }),
            // z and l keep shuffle and repeat off any shifted pair.
            KeyCode::Char('z') => self.queue_mode(
                "shuffle",
                serde_json::json!({
                    "shuffle_enabled": self.queue_details["shuffle_enabled"] != true
                }),
            ),
            KeyCode::Char('l') => {
                // off → all → one → off, matching the controls menu's modes.
                let next = match self.queue_details["repeat_mode"].as_str() {
                    Some("all") => "one",
                    Some("one") => "off",
                    _ => "all",
                };
                self.queue_mode("repeat", serde_json::json!({ "repeat_mode": next }))
            }
            KeyCode::Char('L') => crate::lyrics::open_playing(self),
            KeyCode::Char('m') => {
                let muted = self
                    .players
                    .iter()
                    .find(|p| Some(&p.id) == self.selected_id.as_ref())
                    .and_then(|p| p.details["volume_muted"].as_bool());
                muted
                    .map(|v| {
                        Action::Command(crate::controls::Command::Player {
                            name: "volume_mute",
                            args: serde_json::json!({"muted":!v}),
                        })
                    })
                    .unwrap_or(Action::None)
            }
            KeyCode::Char('+') | KeyCode::Char('=') | KeyCode::Char('-') => {
                Action::Command(crate::controls::Command::Player {
                    name: if key.code == KeyCode::Char('-') {
                        "volume_down"
                    } else {
                        "volume_up"
                    },
                    args: serde_json::json!({}),
                })
            }
            KeyCode::Left | KeyCode::Right => self.seek(if key.code == KeyCode::Left {
                -10.0
            } else {
                10.0
            }),
            KeyCode::Enter | KeyCode::Delete | KeyCode::Char('J') | KeyCode::Char('K')
                if self.focus == Focus::Queue =>
            {
                let Some(item) = self
                    .queue
                    .get(self.queue_cursor)
                    .filter(|t| !t.id.is_empty())
                else {
                    return Action::None;
                };
                let (name, args) = match key.code {
                    KeyCode::Enter => ("play_index", serde_json::json!({"index":item.id})),
                    KeyCode::Delete => (
                        "delete_item",
                        serde_json::json!({"item_id_or_index":item.id}),
                    ),
                    KeyCode::Char('J') => (
                        "move_item",
                        serde_json::json!({"queue_item_id":item.id,"pos_shift":1}),
                    ),
                    _ => (
                        "move_item",
                        serde_json::json!({"queue_item_id":item.id,"pos_shift":-1}),
                    ),
                };
                Action::Command(crate::controls::Command::Queue {
                    id: self.queue_id.clone(),
                    name,
                    args,
                })
            }
            KeyCode::Enter | KeyCode::Char('a') if self.focus == Focus::Search => {
                if let Some(t) = self.results.get(self.search_cursor) {
                    if key.code == KeyCode::Enter {
                        Action::Play(t.uri.clone())
                    } else {
                        Action::Enqueue(t.uri.clone())
                    }
                } else {
                    Action::None
                }
            }
            _ => Action::None,
        }
    }
}

/// Single-line inputs exclude terminal control characters. Reject oversized
/// pastes atomically rather than silently truncating a URL or credential.
pub(crate) fn append_paste(value: &mut String, text: &str, limit: usize) -> bool {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    if text.len() > limit.saturating_sub(value.len()) {
        return false;
    }
    value.push_str(&text);
    true
}

#[derive(Clone, Default)]
pub struct PlayerView {
    pub details: serde_json::Value,
    pub id: String,
    pub name: String,
    pub state: String,
    pub available: bool,
    pub volume: Option<u8>,
}

#[derive(Clone, Default)]
pub struct TrackView {
    pub media: Option<crate::music::Media>,
    pub id: String,
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub duration: f64,
}

impl TrackView {
    /// What it is; a row without details is a track.
    pub fn kind(&self) -> &str {
        self.media.as_ref().map_or("track", |media| &media.kind)
    }

    /// Selection is only for playable tracks, and uses the media URI rather
    /// than a search row's display/fallback URI.
    fn playable_track_uri(&self) -> Option<&str> {
        self.media
            .as_ref()
            .filter(|media| media.kind == "track" && media.available && media.playable)
            .map(|media| media.uri.as_str())
            .filter(|uri| !uri.is_empty())
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Players,
    Music,
    Queue,
    Search,
    /// The library beside an open page or the search results, in the `panes`
    /// layout. While neither covers it, it is the page `Music` stands for.
    Library,
}

/// What the player before showed.
pub struct Leaving {
    player: Option<String>,
    queue: Vec<TrackView>,
    queue_id: String,
    queue_details: serde_json::Value,
    title: String,
    artist: String,
    elapsed: f64,
    duration: f64,
    since: std::time::Instant,
}

/// Seconds within which a position can be that of a track that just started.
/// A crossfade does not begin at its very start.
pub const STARTING: f64 = 20.0;

/// See `App::take_position`.
#[derive(Clone, Copy)]
pub struct Held {
    since: std::time::Instant,
    elapsed: f64,
    at: std::time::Instant,
}

/// A seek that was just made.
pub struct Sought {
    when: std::time::Instant,
    /// The last position that did not fit it, and when that was right.
    refused: Option<(f64, std::time::Instant)>,
}

pub struct App {
    pub music: crate::music::Browser,
    /// Decoded local samples, when MA-TUI itself is a speaker this run.
    pub spectrum: Option<crate::visualizer::Analyzer>,
    pub visualizer: crate::visualizer::Meter,
    /// Persistent identity of MA-TUI's own endpoint, for explaining an empty
    /// visualizer when a different speaker is selected.
    pub local_endpoint: Option<String>,
    /// Whether that endpoint is another running copy of MA-TUI, not this one.
    pub speaker_elsewhere: bool,
    /// Since when local audio has been without its connection.
    pub audio_lost: Option<std::time::Instant>,
    pub content: Focus,
    pub menu: Option<crate::controls::Menu>,
    pub queue_id: String,
    pub queue_details: serde_json::Value,
    pub palette: Palette,
    pub settings: Option<crate::settings::Settings>,
    pub exit: bool,
    pub players: Vec<PlayerView>,
    pub queue: Vec<TrackView>,
    pub results: Vec<TrackView>,
    /// What to say where the results would be, while there are none.
    pub search: Search,
    /// Search marks use media URIs, separate from the Music browser's page marks.
    pub search_selection: HashSet<String>,
    pub selected_id: Option<String>,
    /// What the player before showed, until the new one's queue is there.
    pub leaving: Option<Leaving>,
    pub title: String,
    pub artist: String,
    pub elapsed: f64,
    /// When `elapsed` was last set, so the position can be carried forward
    /// between snapshots. `None` means there is nothing to carry.
    pub elapsed_at: Option<std::time::Instant>,
    /// The seek made last, for as long as positions may not know of it.
    pub sought: Option<Sought>,
    /// A position near the start that waits for the track it belongs to.
    pub held: Option<Held>,
    /// When the next track was asked for.
    pub skipped: Option<std::time::Instant>,
    pub duration: f64,
    /// The running sleep timer as shown, kept up to date by `count_down`.
    pub sleep: Option<String>,
    pub status: String,
    /// The routine notice on screen, and since when.
    pub notice: Option<(String, std::time::Instant)>,
    /// Since when a request has been waiting for its answer.
    pub pending: Option<std::time::Instant>,
    /// Why the queue could not be read, until it can or another is chosen.
    pub queue_error: String,
    pub audio_status: String,
    pub focus: Focus,
    /// Whether the players took the keys from the queue, which stays on screen.
    pub over_queue: bool,
    pub player_cursor: usize,
    pub queue_cursor: usize,
    pub search_cursor: usize,
    /// What the queue and the search results are narrowed to. That of an open
    /// page is the page's.
    pub queue_filter: String,
    pub result_filter: String,
    /// Whether keys go to the filter of the focused pane.
    pub narrowing: bool,
    pub editing: bool,
    pub query: String,
    pub demo: bool,
    pub connected: bool,
    /// Whether reaching the server failed, rather than not having been tried.
    pub unreachable: bool,
    /// Whether the server is pushing changes rather than being asked for them.
    pub live: bool,
    /// Steps of marquee motion, advanced by the render loop rather than read
    /// from the clock here, so drawing stays a function of state.
    pub tick: u64,
    /// Set while drawing when something on screen is mid-scroll, so the loop
    /// knows this frame is not the final one.
    pub scrolling: bool,
    /// The cover for what is playing, when there is one and it is wanted.
    pub artwork: Option<crate::artwork::Art>,
    /// Bumped whenever the cover changes, so a renderer that writes outside the
    /// cell grid knows when what it drew is stale.
    pub artwork_generation: u64,
    /// The details pane, when open. It takes the browser column and the keys.
    pub details: Option<crate::details::Details>,
    /// Chapters of the playing item, named by its URI. Read them through
    /// `Chapters::current`, which hides a list loaded for another item.
    pub chapters: crate::chapters::Chapters,
    /// The audiobook whose chapter picker was asked for and has not arrived,
    /// so a slow answer opens only for that request.
    pub chapter_picker: Option<String>,
    /// The item whose bookmarks were asked for and have not arrived.
    pub bookmark_picker: Option<String>,
    /// The API schema the server reports, once known.
    pub schema: Option<u32>,
    /// How covers are drawn.
    pub renderer: crate::artwork::Renderer,
    /// The size of a cell in pixels, where the terminal reports it.
    pub cell: Option<(u16, u16)>,
    /// Where the cover was laid out this frame, for a renderer that has to
    /// write into it after the cells have been flushed.
    pub artwork_area: Option<Rect>,
    /// How the spectrum is drawn, from configuration.
    pub spectrum_style: crate::config::Spectrum,
    /// Show audio file format and DSP path in the player.
    pub audio_details: bool,
    /// Draw the progress bar with braille dots instead of a plain bar.
    pub braille_seek_bar: bool,
    /// Show transport buttons in the player bar.
    pub player_buttons: bool,
    pub layout: crate::config::Layout,
    pub custom_layout: Option<crate::layout::LayoutNode>,
    pub layout_editor: Option<crate::layout_editor::LayoutEditor>,
    pub source: crate::config::Source,
    pub track_action: crate::config::TrackAction,
    /// Where the last frame put things, for the mouse.
    pub mouse: crate::mouse::Mouse,
    /// Name the keys at the bottom; off leaves one status line.
    pub key_hints: bool,
    /// Ask before `q` quits, from configuration.
    pub confirm_quit: bool,
    /// Show confirmations and text prompts as centered modal pop-ups.
    pub modal_popups: bool,
    /// Keyboard shortcut bindings, from configuration.
    pub keys: crate::keys::Keymap,
    /// Newer MA-TUI version string reported by the daily release check.
    pub update_available: Option<String>,
    /// Set while drawing when the spectrum is on screen. It is driven by the
    /// audio rather than by state changes, so it needs frames of its own; the
    /// rest of the interface still costs nothing when nothing has changed.
    pub animating: bool,
}

impl Default for App {
    fn default() -> Self {
        Self {
            music: crate::music::Browser::default(),
            spectrum: None,
            visualizer: crate::visualizer::Meter::default(),
            local_endpoint: None,
            speaker_elsewhere: false,
            audio_lost: None,
            content: Focus::Music,
            menu: None,
            queue_id: String::new(),
            queue_details: serde_json::Value::Null,
            palette: Palette::default(),
            settings: None,
            exit: false,
            players: vec![],
            queue: vec![],
            results: vec![],
            search: Search::Idle,
            search_selection: HashSet::new(),
            selected_id: None,
            leaving: None,
            title: "No player selected".into(),
            artist: "Select a player and press Enter".into(),
            elapsed: 0.0,
            elapsed_at: None,
            sought: None,
            held: None,
            skipped: None,
            duration: 0.0,
            sleep: None,
            status: "Disconnected".into(),
            notice: None,
            pending: None,
            queue_error: String::new(),
            audio_status: "Local audio · disabled".into(),
            focus: Focus::Players,
            over_queue: false,
            player_cursor: 0,
            queue_cursor: 0,
            search_cursor: 0,
            queue_filter: String::new(),
            result_filter: String::new(),
            narrowing: false,
            editing: false,
            query: String::new(),
            demo: false,
            connected: false,
            unreachable: false,
            live: false,
            tick: 0,
            artwork: None,
            artwork_generation: 0,
            chapters: crate::chapters::Chapters::default(),
            details: None,
            chapter_picker: None,
            bookmark_picker: None,
            schema: None,
            renderer: Default::default(),
            cell: None,
            artwork_area: None,
            spectrum_style: crate::config::Spectrum::default(),
            audio_details: true,
            braille_seek_bar: false,
            player_buttons: false,
            layout: crate::config::Layout::default(),
            custom_layout: None,
            layout_editor: None,
            source: crate::config::Source::default(),
            track_action: crate::config::TrackAction::default(),
            mouse: crate::mouse::Mouse::default(),
            key_hints: true,
            confirm_quit: false,
            modal_popups: true,
            keys: crate::keys::Keymap::default(),
            update_available: None,
            scrolling: false,
            animating: false,
        }
    }
}

pub fn draw(frame: &mut Frame, app: &mut App) {
    // Only the drawing sees it. Keys and clicks work on the new player's queue,
    // so none of them can reach the one before.
    app.swap_leaving();
    draw_screen(frame, app);
    app.swap_leaving();
}

fn draw_screen(frame: &mut Frame, app: &mut App) {
    let palette = app.palette;
    app.mouse.clear();
    app.scrolling = false;
    app.artwork_area = None;
    if let Some(settings) = &app.settings {
        settings.draw(frame, palette, &app.mouse);
        return;
    }
    let area = frame.area();
    frame.render_widget(
        Block::default().style(
            Style::default()
                .bg(palette.background)
                .fg(palette.foreground),
        ),
        area,
    );
    if area.width < 50 || area.height < 16 {
        frame.render_widget(
            Paragraph::new("MA-TUI\nResize to 50 x 16\nq: quit")
                .style(Style::default().fg(palette.accent)),
            area,
        );
        return;
    }
    app.settle();
    if matches!(
        app.layout,
        crate::config::Layout::Classic | crate::config::Layout::Panes
    ) {
        crate::panes::draw(frame, app, area);
        return;
    }
    // Keep the queue and browser at least three rows tall. Full key labels wrap
    // at separators, while cramped terminals show a compact set of full labels.
    // The player carries the spectrum when this run has local audio.
    let strip = strip_rows(app, area.height);
    let spectrum_gap = u16::from(strip > 0);
    let button_row = u16::from(app.player_buttons && area.height >= 18);
    let mut quality = if app.audio_details {
        crate::presentation::quality(&app.queue_details, app.selected_id.as_deref())
    } else {
        Vec::new()
    };
    if app.source != crate::config::Source::Off {
        if let Some(playing) = crate::source::playing(&app.queue_details) {
            if let Some(first) = quality.first_mut() {
                first.insert_str(0, " · ");
            }
            quality.insert(0, crate::source::name(&playing));
        }
    }
    let quality_row = u16::from(!quality.is_empty());
    // A cover needs rows of its own: it must not depend on the spectrum being
    // there, and three content rows would leave it too small to recognise.
    let cover = if app.artwork.is_some() && area.height >= 24 {
        10
    } else {
        0
    };
    // Big bordered player pane: top/bottom borders (2) + title, artist/time, seek (3)
    // + optional quality, spectrum, gap, and buttons.
    let player_rows = (5 + quality_row + strip + spectrum_gap + button_row).max(cover + 2);
    let (message_rows, key_hints) = if app.layout_editor.is_some() || app.key_hints {
        (2, Vec::new())
    } else {
        let min_panes = 7 + 1 + player_rows;
        (
            1,
            hint_rows(
                app,
                area.width as usize,
                area.height.saturating_sub(min_panes) as usize,
            ),
        )
    };
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(message_rows),
        Constraint::Length(key_hints.len() as u16),
    ])
    .split(area);
    let mode = if app.demo {
        "OFFLINE DEMO · sample data"
    } else {
        "MUSIC ASSISTANT · LOCAL + REMOTE"
    };
    // Say which way state is arriving, so a stream that quietly fell back to
    // polling is visible rather than indistinguishable.
    let feed = match (app.demo, app.connected, app.live) {
        (true, ..) => String::new(),
        (_, true, true) => "  ·  live".into(),
        (_, true, false) => "  ·  polling".into(),
        _ => String::new(),
    };
    let badge = concat!("  MA-TUI v", env!("CARGO_PKG_VERSION"), "  ");
    let left_text = format!("  {mode}");
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(badge, palette.filled()),
            Span::raw(left_text.as_str()),
            Span::styled(feed.as_str(), Style::default().fg(palette.secondary)),
        ])),
        rows[0],
    );
    if let Some(latest) = &app.update_available {
        let notice = format!(" Update v{latest} available ");
        let used = columns(badge) + columns(&left_text) + columns(&feed);
        let need = columns(&notice);
        if used + 2 + need <= rows[0].width as usize {
            frame.render_widget(
                Paragraph::new(Line::styled(notice, palette.filled())),
                Rect {
                    x: rows[0].right() - need as u16,
                    y: rows[0].y,
                    width: need as u16,
                    height: 1,
                },
            );
        }
    }

    let tree = if app.layout == crate::config::Layout::Custom {
        app.custom_layout
            .clone()
            .unwrap_or_else(crate::layout::LayoutNode::classic)
    } else {
        crate::layout::LayoutNode::classic()
    };
    let listed_players = (app.players.len() * 2 + 2) as u16 + connection_rows(app);
    let placements = tree.resolve(rows[1], &|kind, axis, container| match (kind, axis) {
        (crate::layout::PaneKind::PlayerBig, crate::layout::Axis::Vertical) => {
            Some(player_rows.min(container.height.saturating_sub(3)))
        }
        (crate::layout::PaneKind::PlayerCompact, crate::layout::Axis::Vertical) => {
            Some(6u16.min(container.height.saturating_sub(3)))
        }
        (crate::layout::PaneKind::Players, crate::layout::Axis::Vertical) => {
            Some(listed_players.clamp(3, (container.height / 2).max(3)))
        }
        _ => None,
    });
    let modal = app.modal_popups
        && app
            .menu
            .as_ref()
            .is_some_and(crate::controls::Menu::is_modal);
    for (kind, rect) in placements {
        match kind {
            crate::layout::PaneKind::PlayerBig => {
                draw_now_playing(frame, app, rect, &quality, strip, spectrum_gap, button_row)
            }
            crate::layout::PaneKind::PlayerCompact => crate::panes::draw_playbar(frame, app, rect),
            crate::layout::PaneKind::Players => draw_players(frame, app, rect),
            crate::layout::PaneKind::Queue => draw_queue(frame, app, rect),
            crate::layout::PaneKind::Library => crate::panes::draw_library(frame, app, rect),
            crate::layout::PaneKind::Browser => {
                if app.menu.is_some() && !modal {
                    let inner = crate::panes::framed_pane(frame, rect, palette, "", true);
                    crate::controls::draw(frame, app, inner);
                } else if app.details.is_some() {
                    let inner = crate::panes::framed_pane(frame, rect, palette, "", true);
                    crate::details::draw(frame, app, inner);
                } else if app.content == Focus::Search || app.focus == Focus::Search || app.editing
                {
                    draw_search(frame, app, rect);
                } else {
                    crate::music::draw(frame, app, rect);
                }
            }
        }
    }

    rule(frame, rows[2], palette);
    if app.key_hints && !app.editing && rows[2].width > 6 {
        let status = status_line(app);
        if !status.is_empty() {
            let fit = fit_columns(&status, rows[2].width.saturating_sub(6) as usize);
            let text = format!(" {fit} ");
            let style = if app.unreachable {
                status_style(app)
            } else {
                Style::default()
            };
            frame.render_widget(
                Paragraph::new(text.as_str()).style(style),
                Rect {
                    x: rows[2].x + 2,
                    y: rows[2].y,
                    width: columns(&text) as u16,
                    height: 1,
                },
            );
        }
    }

    const REMINDERS: &str = "/ Search · ? Help · F2 Settings";
    let shortcuts_width = columns(REMINDERS);
    let dim = Style::default().fg(palette.secondary);
    if let Some(editor) = &app.layout_editor {
        editor.draw_bar(frame, rows[3], palette);
        return;
    }
    let first_line_width = if app.key_hints {
        let full_width = rows[3].width as usize;
        let first_width = if !takes_input(app) && full_width >= 80 {
            full_width.saturating_sub(shortcuts_width + 2)
        } else {
            full_width
        };
        let [row0, row1] = classic_hint_rows(app, first_width, full_width);
        let row0_style = if app.editing { Style::default() } else { dim };
        frame.render_widget(
            Paragraph::new(row0.as_str()).style(row0_style),
            Rect {
                height: 1,
                ..rows[3]
            },
        );
        frame.render_widget(
            Paragraph::new(row1.as_str()).style(dim),
            Rect {
                y: rows[3].y + 1,
                height: 1,
                ..rows[3]
            },
        );
        columns(&row0)
    } else {
        let mut msg = Paragraph::new(message(app));
        if app.unreachable {
            msg = msg.style(status_style(app));
        }
        frame.render_widget(msg, rows[3]);
        frame.render_widget(Paragraph::new(key_hints.join("\n")).style(dim), rows[4]);
        columns(&status_line(app))
    };
    if !takes_input(app)
        && rows[3].height > 0
        && first_line_width + 2 + shortcuts_width <= rows[3].width as usize
    {
        let shortcuts = [
            ("/ Search", crossterm::event::KeyCode::Char('/')),
            ("? Help", crossterm::event::KeyCode::Char('?')),
            ("F2 Settings", crossterm::event::KeyCode::F(2)),
        ];
        let mut x = rows[3].right() - shortcuts_width as u16;
        for (index, (label, code)) in shortcuts.into_iter().enumerate() {
            if index > 0 {
                frame.render_widget(
                    Paragraph::new(" · ").style(dim),
                    Rect {
                        x,
                        y: rows[3].y,
                        width: 3,
                        height: 1,
                    },
                );
                x += 3;
            }
            let rect = Rect {
                x,
                y: rows[3].y,
                width: label.len() as u16,
                height: 1,
            };
            frame.render_widget(Paragraph::new(label).style(dim), rect);
            app.mouse.add(rect, Spot::Key(code));
            x += rect.width;
        }
    }
    if modal {
        crate::controls::draw_modal(frame, app, area);
    }
}

/// Said once by a copy that leaves the speaker to one already running.
pub const ELSEWHERE: &str =
    "Another MA-TUI is running and plays the music; this one is a remote control";

/// Said when that one has gone.
pub const TAKEN_OVER: &str = "This MA-TUI now plays the music on this computer";

/// What the bottom status line says when key hints are off: the status, with
/// local audio only when it is in trouble.
fn message(app: &App) -> String {
    if app.editing {
        return format!("Search: {}▏  [Enter: submit · Esc: cancel]", app.query);
    }
    status_line(app)
}

/// The status stands out while the server is out of reach.
pub(crate) fn status_style(app: &App) -> Style {
    if app.unreachable {
        Style::default()
            .fg(app.palette.accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(app.palette.secondary)
    }
}

/// The most rows that takes from the players.
pub(crate) fn connection_rows(app: &App) -> u16 {
    if app.connected {
        0
    } else {
        2
    }
}

/// Say above the players that there is no connection, as they are then the last
/// known ones or none at all. Returns what is left of the area.
pub(crate) fn draw_connection(frame: &mut Frame, app: &App, area: Rect) -> Rect {
    if app.connected || area.height == 0 {
        return area;
    }
    let (text, style) = if app.unreachable {
        ("Not connected, retrying…", status_style(app))
    } else {
        ("Connecting…", Style::default().fg(app.palette.secondary))
    };
    let lines = (columns(text) as u16)
        .div_ceil(area.width.max(1))
        .min(area.height);
    frame.render_widget(
        Paragraph::new(text)
            .style(style)
            .wrap(ratatui::widgets::Wrap { trim: true }),
        Rect {
            height: lines,
            ..area
        },
    );
    Rect {
        y: area.y + lines,
        height: area.height - lines,
        ..area
    }
}

/// The status, with local audio before it only when that is in trouble.
pub(crate) fn status_line(app: &App) -> String {
    let state = app.audio_status.split(" · ").nth(1).unwrap_or_default();
    let trouble = ["reconnecting", "recovering", "failed", "unknown"]
        .iter()
        .any(|word| state.starts_with(word));
    let line = app.status.lines().next().unwrap_or_default().to_owned();
    if trouble {
        // What it is and why, without the format of the file, which begins with
        // the name of a codec in capitals.
        let mut parts: Vec<_> = app.audio_status.split(" · ").collect();
        parts.truncate(3);
        if parts.len() > 2 && !parts[2].starts_with(|c: char| c.is_ascii_lowercase()) {
            parts.pop();
        }
        if !line.is_empty() {
            parts.push(&line);
        }
        return parts.join(" · ");
    }
    line
}

/// Whether a menu, the details view or a text field has the keys, which work
/// differently there.
fn takes_input(app: &App) -> bool {
    app.menu.is_some()
        || app.details.is_some()
        || app.music.filtering
        || app.narrowing
        || app.editing
}

/// Keys for the focused pane, with transport controls when they are active.
fn hints(app: &App) -> &'static str {
    if let Some(menu) = &app.menu {
        return if menu.prompt.is_some() {
            "Enter submit input · Esc cancel input"
        } else if menu.filtering {
            "Enter choose option · Esc clear filter · Up/Down move"
        } else {
            "Enter choose option · / filter menu · Esc close menu · Up/Down move"
        };
    }
    if app.details.is_some() {
        return "Up/Down scroll · PgUp/PgDn page · Esc close details";
    }
    if app.music.filtering {
        return "Enter apply filter · Esc cancel filter";
    }
    if app.narrowing {
        return "Enter keep filter · Esc clear filter · Up/Down move";
    }
    if app.editing {
        return "Enter submit search · Ctrl-U clear · Esc cancel search";
    }
    match app.focus {
        Focus::Players => {
            "Enter select speaker · Up/Down move · Tab change pane · b music · / search · F2 settings"
        }
        Focus::Queue => {
            "Enter play item · P item menu · Delete remove item · Shift-J/K move item · c clear queue · r reload · Tab change pane · b music"
        }
        Focus::Music if matches!(&app.music.page.target, crate::music::Target::Library { .. }) => {
            "Enter open/play menu · P playback menu · x select track · A selected replace/add menu · a add item or choose queue · N play next · f favourite · i details · Esc back · r reload · [/] previous/next page · o sort · Ctrl-F filter · / search · Tab change pane"
        }
        Focus::Music if matches!(&app.music.page.target, crate::music::Target::Podcast { .. }) => {
            "Enter open/play menu · P playback menu · x select track · A selected replace/add menu · a add item or choose queue · N play next · f favourite · Esc back · r reload · [/] previous/next page · / search · Tab change pane"
        }
        Focus::Music if app.music.page.editable_playlist().is_some() => {
            "Enter open/play menu · P playback menu · H play from here · Delete remove track · Shift-J/K move track · x select track · A selected replace/add menu · a add item or choose queue · N play next · f favourite · i details · Esc back · r reload · / search · Tab change pane"
        }
        Focus::Music if app.music.page.is_ordered_collection() => {
            "Enter open/play menu · P playback menu · H play from here · x select track · A selected replace/add menu · a add item or choose queue · N play next · f favourite · i details · Esc back · r reload · / search · Tab change pane"
        }
        Focus::Library => "Enter open · Up/Down move · Esc back to the page · Tab change pane",
        Focus::Music => {
            "Enter open/play menu · P playback menu · x select track · A selected replace/add menu · a add item or choose queue · N play next · f favourite · i details · Esc back · r reload · / search · Tab change pane"
        }
        Focus::Search => {
            "Enter open/play menu · P playback menu · x select track · A selected replace/add menu · a add item or choose queue · N play next · f favourite · i details · / search · Esc back · Tab change pane"
        }
    }
}

const TRANSPORT_HINTS: &str = "Space/p pause/resume · </> previous/next · s stop · +/- volume · m mute · z shuffle · l repeat · L lyrics · ? controls";
/// The same keys while the playing item has chapters to move between.
const CHAPTER_HINTS: &str = "Space/p pause/resume · </> previous/next · (/) chapter · s stop · +/- volume · m mute · z shuffle · l repeat · L lyrics · ? controls";

/// Wrap only between labels: splitting a shortcut from its operation leaves
/// the exact orphan abbreviations these hints are meant to replace.
pub(crate) fn hint_rows(app: &App, width: usize, max_rows: usize) -> Vec<String> {
    // Without hints, only a view with keys of its own still names them. The
    // search field already does, on its own line.
    if !app.key_hints && (!takes_input(app) || app.editing) {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let transport = if !takes_input(app) {
        if app.chapters.current(&app.queue_details).is_empty() {
            TRANSPORT_HINTS
        } else {
            CHAPTER_HINTS
        }
    } else {
        ""
    };
    for group in [hints(app), transport]
        .into_iter()
        .filter(|group| !group.is_empty())
    {
        let mut row = String::new();
        for label in group.split(" · ") {
            if !row.is_empty() && row.chars().count() + 3 + label.chars().count() > width {
                rows.push(std::mem::take(&mut row));
            }
            if !row.is_empty() {
                row.push_str(" · ");
            }
            row.push_str(label);
        }
        rows.push(row);
    }
    if rows.len() <= max_rows {
        return rows;
    }

    // At the 50x16 minimum there are only three rows left for hints. Keep the
    // important pane actions and the route to the full controls menu readable.
    let compact = if let Some(menu) = &app.menu {
        if menu.prompt.is_some() {
            [
                "Enter submit input · Esc cancel input",
                "Type to edit input",
            ]
        } else if menu.filtering {
            [
                "Enter choose option · Esc clear filter",
                "Type to filter options",
            ]
        } else {
            ["Enter choose option · Esc close menu", "/ filter menu"]
        }
    } else if app.details.is_some() {
        ["Up/Down scroll · Esc close details", "PgUp/PgDn page"]
    } else if app.music.filtering {
        [
            "Enter apply filter · Esc cancel filter",
            "Type to edit filter",
        ]
    } else if app.narrowing {
        [
            "Enter keep filter · Esc clear filter",
            "Type to edit filter",
        ]
    } else if app.editing {
        ["Enter submit search · Esc cancel search", "Type a query"]
    } else {
        match app.focus {
            Focus::Players => [
                "Enter select speaker · Tab change pane",
                "b music · / search · F2 settings",
            ],
            Focus::Queue => [
                "Enter play item · c clear queue",
                "Delete remove item · Shift-J/K move item",
            ],
            Focus::Music | Focus::Search | Focus::Library => [
                "Enter open/play menu · P playback menu",
                "A replace/add selected · a add item / choose queue",
            ],
        }
    };
    let compact_transport = (!transport.is_empty()).then_some(
        if !app.chapters.current(&app.queue_details).is_empty() {
            "Space/p pause/resume · (/) chapter · ? controls"
        } else {
            "Space/p pause/resume · ? controls"
        },
    );
    if max_rows == 2 {
        if let Some(t) = compact_transport {
            return vec![compact[0].to_owned(), t.to_owned()];
        }
    }
    compact
        .into_iter()
        .chain(compact_transport)
        .take(max_rows)
        .map(str::to_owned)
        .collect()
}

fn pack_labels(labels: &[&str], width: usize) -> (String, usize) {
    let mut row = String::new();
    let mut used = 0;
    let mut count = 0;
    for label in labels {
        let sep = if count == 0 { 0 } else { 3 };
        let label_width = columns(label);
        if used + sep + label_width > width {
            break;
        }
        if count > 0 {
            row.push_str(" · ");
        }
        row.push_str(label);
        used += sep + label_width;
        count += 1;
    }
    (row, count)
}

fn compact_pane_hint(app: &App) -> &'static str {
    match app.focus {
        Focus::Players => "Enter select speaker · Tab change pane",
        Focus::Queue => "Enter play item · c clear queue",
        Focus::Music | Focus::Search | Focus::Library => "Enter open/play menu · P playback menu",
    }
}

/// Exactly two bottom rows for `classic` when `key_hints` is on, keeping row 1
/// short enough to share its line with the bottom-right reminders on wide panes.
fn classic_hint_rows(app: &App, first_width: usize, full_width: usize) -> [String; 2] {
    if app.editing {
        let row1 = hint_rows(app, full_width, 1)
            .into_iter()
            .next()
            .unwrap_or_default();
        return [
            format!("Search: {}▏  [Enter: submit · Esc: cancel]", app.query),
            row1,
        ];
    }
    if takes_input(app) {
        let mut rows = hint_rows(app, full_width, 2).into_iter();
        return [
            rows.next().unwrap_or_default(),
            rows.next().unwrap_or_default(),
        ];
    }
    let pane_labels: Vec<&str> = hints(app)
        .split(" · ")
        .filter(|label| first_width == full_width || !matches!(*label, "/ search" | "F2 settings"))
        .collect();
    let transport = if app.chapters.current(&app.queue_details).is_empty() {
        TRANSPORT_HINTS
    } else {
        CHAPTER_HINTS
    };
    let transport_labels: Vec<&str> = transport.split(" · ").collect();

    let (row0, used0) = pack_labels(&pane_labels, first_width);
    if used0 == pane_labels.len() && columns(transport) <= full_width {
        return [row0, transport.to_owned()];
    }

    let all: Vec<&str> = pane_labels
        .iter()
        .chain(transport_labels.iter())
        .copied()
        .collect();
    let (flow0, used_all0) = pack_labels(&all, first_width);
    let (flow1, used_all1) = pack_labels(&all[used_all0..], full_width);
    if used_all0 + used_all1 == all.len() {
        return [flow0, flow1];
    }

    if matches!(app.focus, Focus::Music | Focus::Search) && first_width >= 67 && full_width >= 100 {
        const ROW0_CORE: [&str; 3] = [
            "Enter open/play menu",
            "P playback menu",
            "a add item or choose queue",
        ];
        const ROW1_CORE: [&str; 2] = ["x select track", "A selected replace/add menu"];
        let controls = "? controls";
        let mut row0_candidates: Vec<&str> = ROW0_CORE.into_iter().collect();
        row0_candidates.extend(
            pane_labels
                .iter()
                .copied()
                .filter(|label| !ROW0_CORE.contains(label) && !ROW1_CORE.contains(label)),
        );
        let (row0, _) = pack_labels(&row0_candidates, first_width);
        let mut row1_candidates: Vec<&str> = ROW1_CORE.into_iter().collect();
        row1_candidates.extend(
            transport_labels
                .into_iter()
                .filter(|label| *label != controls),
        );
        let prefix_width = full_width.saturating_sub(columns(controls) + 3);
        let (prefix, _) = pack_labels(&row1_candidates, prefix_width);
        let row1 = if prefix.is_empty() {
            controls.to_owned()
        } else {
            format!("{prefix} · {controls}")
        };
        return [row0, row1];
    }

    let row0 = if first_width < 60 {
        compact_pane_hint(app).to_owned()
    } else {
        row0
    };
    let row1 = if columns(transport) <= full_width {
        transport.to_owned()
    } else {
        let controls = "? controls";
        let rest: Vec<&str> = transport_labels
            .into_iter()
            .filter(|label| *label != controls)
            .collect();
        let prefix_width = full_width.saturating_sub(columns(controls) + 3);
        let (prefix, _) = pack_labels(&rest, prefix_width);
        if prefix.is_empty() {
            controls.to_owned()
        } else {
            format!("{prefix} · {controls}")
        }
    };
    [row0, row1]
}

/// Rows the spectrum strip takes as part of the player, or none when this run
/// has no local audio to analyze or the terminal is too short to spare them.
fn strip_rows(app: &App, height: u16) -> u16 {
    if app.shows_spectrum() && height >= 26 {
        5
    } else {
        0
    }
}

/// Audio quality + music source line for the big player pane.
pub(crate) fn big_player_quality(app: &App) -> Vec<String> {
    let mut quality = if app.audio_details {
        crate::presentation::quality(&app.queue_details, app.selected_id.as_deref())
    } else {
        Vec::new()
    };
    if app.source != crate::config::Source::Off {
        if let Some(playing) = crate::source::playing(&app.queue_details) {
            if let Some(first) = quality.first_mut() {
                first.insert_str(0, " · ");
            }
            quality.insert(0, crate::source::name(&playing));
        }
    }
    quality
}

/// Height of the big bordered player pane for a terminal of `screen_height` rows.
pub(crate) fn big_player_height(app: &App, screen_height: u16) -> u16 {
    let strip = strip_rows(app, screen_height);
    let spectrum_gap = u16::from(strip > 0);
    let button_row = u16::from(app.player_buttons && screen_height >= 18);
    let quality_row = u16::from(!big_player_quality(app).is_empty());
    let cover = if app.artwork.is_some() {
        if screen_height >= 30 {
            10
        } else if screen_height >= 26 {
            8
        } else if screen_height >= 22 {
            6
        } else {
            4
        }
    } else {
        0
    };
    (5 + quality_row + strip + spectrum_gap + button_row).max(cover + 2)
}

/// Draw the big bordered player pane, sizing its optional rows to `screen_height`.
pub(crate) fn draw_big_player(frame: &mut Frame, app: &mut App, area: Rect, screen_height: u16) {
    let quality = big_player_quality(app);
    let strip = strip_rows(app, screen_height);
    let spectrum_gap = u16::from(strip > 0);
    let button_row = u16::from(app.player_buttons && screen_height >= 18);
    draw_now_playing(frame, app, area, &quality, strip, spectrum_gap, button_row);
}

/// The player: what is on, what it is doing, and what it sounds like.
fn draw_now_playing(
    frame: &mut Frame,
    app: &mut App,
    area: Rect,
    quality: &[String],
    strip: u16,
    spectrum_gap: u16,
    button_row: u16,
) {
    app.mouse.add(area, Spot::Player);
    let palette = app.palette;
    let dim = Style::default().fg(palette.secondary);
    let player = app.shown_player().cloned();
    let player = player.as_ref();
    let where_playing = match player {
        Some(p) if !p.available => format!("NOW PLAYING · {} · UNAVAILABLE", p.name.to_uppercase()),
        Some(p) => format!("NOW PLAYING · {}", p.name.to_uppercase()),
        None => "NO SPEAKER SELECTED".into(),
    };
    let outer = area;
    let inner = crate::panes::framed_pane(frame, outer, palette, &where_playing, false);

    // Shuffle/repeat/sleep labels sit on the right of the player's top border.
    let mut order_parts: Vec<(String, crossterm::event::KeyCode)> = Vec::new();
    if !app.queue_id.is_empty() && app.queue_details["is_dynamic"] != true {
        order_parts.push((
            format!(
                "SHUFFLE {}",
                on_off(app.queue_details["shuffle_enabled"] == true)
            ),
            crossterm::event::KeyCode::Char('z'),
        ));
        order_parts.push((
            match app.queue_details["repeat_mode"].as_str() {
                Some("all") => "REPEAT ALL",
                Some("one") => "REPEAT ONE",
                _ => "REPEAT OFF",
            }
            .into(),
            crossterm::event::KeyCode::Char('l'),
        ));
    }
    let order_width: usize = order_parts
        .iter()
        .map(|(label, _)| columns(label))
        .sum::<usize>()
        + order_parts.len().saturating_sub(1) * 3;
    let mut right = Vec::new();
    let mut mode_spots = Vec::new();
    let mut offset = 0usize;
    let show_order = match &app.sleep {
        Some(sleep) => {
            right.push(Span::styled(
                sleep.clone(),
                Style::default().fg(palette.accent),
            ));
            offset = columns(sleep);
            let fits = offset + 3 + order_width + 30 <= outer.width as usize;
            if fits && !order_parts.is_empty() {
                right.push(Span::raw(" · "));
                offset += 3;
            }
            fits
        }
        None => true,
    };
    if show_order {
        for (index, (label, code)) in order_parts.into_iter().enumerate() {
            if index > 0 {
                right.push(Span::raw(" · "));
                offset += 3;
            }
            let width = columns(&label);
            mode_spots.push((offset, width, code));
            right.push(Span::raw(label));
            offset += width;
        }
    }
    if !right.is_empty() && outer.width > 6 {
        let mut padded = vec![Span::raw(" ")];
        padded.extend(right);
        padded.push(Span::raw(" "));
        let line = Line::from(padded);
        let right_width = line.width() as u16;
        let max_right = outer
            .width
            .saturating_sub(columns(&where_playing) as u16 + 6);
        if right_width <= max_right {
            let start_x = outer.right().saturating_sub(right_width + 1);
            let rect = Rect {
                x: start_x,
                y: outer.y,
                width: right_width,
                height: 1,
            };
            frame.render_widget(Paragraph::new(line).style(dim), rect);
            for (offset, width, code) in mode_spots {
                let spot = Rect {
                    x: start_x.saturating_add(1 + offset as u16),
                    y: outer.y,
                    width: width as u16,
                    height: 1,
                }
                .intersection(outer);
                app.mouse.add(spot, Spot::Key(code));
            }
        }
    }

    let area = match app.artwork.as_ref().filter(|_| inner.height >= 4) {
        Some(art) => {
            // Half blocks carry two pixels a cell whatever its real shape.
            let cell = app.cell.filter(|_| app.renderer.draws_pixels());
            let (columns, height) = crate::artwork::square(inner.width / 3, inner.height, cell);
            let split =
                Layout::horizontal([Constraint::Length(columns), Constraint::Min(20)]).spacing(2);
            let parts = split.split(inner);
            if app.renderer.draws_pixels() {
                // Pixels are written after the cells are flushed, so the region
                // is only claimed here: left blank so the cell renderer has
                // nothing to put back over the image on a later frame.
                app.artwork_area = Some(Rect { height, ..parts[0] });
            } else {
                frame.render_widget(
                    Paragraph::new(art.half_blocks(parts[0].width, parts[0].height)),
                    parts[0],
                );
            }
            parts[1]
        }
        None => inner,
    };
    let quality_row = u16::from(!quality.is_empty());
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(quality_row),
        Constraint::Length(strip),
        Constraint::Length(spectrum_gap),
        Constraint::Length(1),
        Constraint::Length(button_row),
    ])
    .split(area);

    // The title carries the most weight on screen, so it scrolls rather than
    // being cut off.
    let (title, scrolling) = marquee(&app.title, rows[0].width as usize, app.tick);
    app.scrolling |= scrolling;
    app.mouse
        .add(rows[0], Spot::Key(crossterm::event::KeyCode::Char(' ')));
    frame.render_widget(
        Paragraph::new(title).style(Style::default().add_modifier(Modifier::BOLD)),
        rows[0],
    );

    // The chapter sits beside the byline, taking at most half of its room.
    let chapter = crate::chapters::label(app.chapters.current(&app.queue_details), app.elapsed)
        .unwrap_or_default();
    let short_time = format!("{} / {}", duration(app.elapsed), duration(app.duration));
    let time = if app.duration > 0.0 {
        let left = (app.duration - app.elapsed).max(0.0);
        let full = format!("{short_time} (-{})", duration(left));
        if columns(&full) + 12 <= rows[1].width as usize {
            full
        } else {
            short_time
        }
    } else {
        short_time
    };
    let time_width = (columns(&time) as u16)
        .saturating_add(2)
        .max(16)
        .min(rows[1].width.saturating_sub(10));
    // Measured in columns, not characters: a wide name would otherwise be
    // clipped by the layout instead of ending in an ellipsis.
    let chapter_width = (columns(&chapter) as u16)
        .saturating_add(2)
        .min(rows[1].width.saturating_sub(time_width) / 2);
    let chapter = fit_columns(&chapter, chapter_width.saturating_sub(2) as usize);
    let second = Layout::horizontal([
        Constraint::Min(10),
        Constraint::Length(if chapter.is_empty() { 0 } else { chapter_width }),
        Constraint::Length(time_width),
    ])
    .split(rows[1]);
    frame.render_widget(Paragraph::new(app.artist.clone()).style(dim), second[0]);
    frame.render_widget(
        Paragraph::new(chapter)
            .style(Style::default().fg(palette.accent))
            .alignment(ratatui::layout::Alignment::Right),
        second[1],
    );
    frame.render_widget(
        Paragraph::new(time)
            .style(dim)
            .alignment(ratatui::layout::Alignment::Right),
        second[2],
    );

    if quality_row > 0 {
        let text = (1..=quality.len())
            .rev()
            .map(|parts| quality[..parts].concat())
            .find(|text| columns(text) <= rows[2].width as usize)
            .unwrap_or_else(|| fit_columns(&quality[0], rows[2].width as usize));
        let playing_source = (app.source != crate::config::Source::Off)
            .then(|| crate::source::playing(&app.queue_details))
            .flatten();
        let line = if let Some(playing) = &playing_source {
            let src_name = crate::source::name(playing);
            let colour = crate::source::domain_colour(playing).unwrap_or(palette.secondary);
            if let Some(rest) = text.strip_prefix(&src_name) {
                Line::from(vec![
                    Span::styled(src_name, Style::default().fg(colour)),
                    Span::styled(rest.to_owned(), dim),
                ])
            } else {
                Line::styled(text, dim)
            }
        } else {
            Line::styled(text, dim)
        };
        frame.render_widget(Paragraph::new(line), rows[2]);
    }
    if strip > 0 {
        let reason = spectrum(app, rows[3].width);
        // Bars follow the audio, not the state of the interface, so this frame
        // is never the last one while they are on screen.
        app.animating |= reason.is_none();
        crate::visualizer::render(
            frame,
            rows[3],
            palette,
            &app.visualizer,
            reason.as_deref(),
            app.spectrum_style,
        );
    }
    draw_transport(frame, app, rows[5]);
    if button_row > 0 {
        draw_button_row(frame, app, rows[6]);
    }
    // Show status / errors on the bottom border of the player pane (matching
    // panes::draw_playbar).
    let status = status_line(app);
    if !status.is_empty() && outer.height > 1 && outer.width > 6 {
        let fit = fit_columns(&status, outer.width.saturating_sub(6) as usize);
        let text = format!(" {fit} ");
        let style = if app.unreachable {
            status_style(app)
        } else {
            dim
        };
        frame.render_widget(
            Paragraph::new(text.as_str()).style(style),
            Rect {
                x: outer.x + 2,
                y: outer.bottom() - 1,
                width: columns(&text) as u16,
                height: 1,
            },
        );
    }
}

/// The buttons of the player that fit in `width`: what each says, the key it
/// stands for and whether what it switches is on.
pub(crate) fn player_buttons(
    app: &App,
    width: u16,
) -> Vec<(&'static str, crossterm::event::KeyCode, bool)> {
    use crossterm::event::KeyCode;
    if !app.player_buttons {
        return Vec::new();
    }
    let queue = &app.queue_details;
    let repeats = matches!(queue["repeat_mode"].as_str(), Some("all" | "one"));
    let liked = queue["current_item"]["media_item"]["favorite"] == true;
    let mut buttons = vec![
        ("[Prev]", KeyCode::Char('<'), false),
        ("[Play/Pause]", KeyCode::Char(' '), false),
        ("[Next]", KeyCode::Char('>'), false),
        (
            "[Shuffle]",
            KeyCode::Char('z'),
            queue["shuffle_enabled"] == true,
        ),
        ("[Repeat]", KeyCode::Char('l'), repeats),
        ("[Like]", KeyCode::Char('F'), liked),
        ("[Vol-]", KeyCode::Char('-'), false),
        ("[Vol+]", KeyCode::Char('+'), false),
    ];
    let fits = |buttons: &[(&str, KeyCode, bool)]| {
        let wide: usize = buttons.iter().map(|(label, ..)| label.len() + 1).sum();
        wide <= width as usize + 1
    };
    if !fits(&buttons) {
        buttons.drain(3..6);
    }
    if !fits(&buttons) {
        buttons.clear();
    }
    buttons
}

pub(crate) fn draw_braille_bar(frame: &mut Frame, area: Rect, ratio: f64, palette: Palette) {
    let width = area.width as usize;
    let filled = (ratio.clamp(0.0, 1.0) * width as f64).round() as usize;
    let dim = Style::default().fg(palette.secondary);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("⣿".repeat(filled), Style::default().fg(palette.accent)),
            Span::styled("⣉".repeat(width - filled), dim),
        ])),
        area,
    );
}

fn draw_button_row(frame: &mut Frame, app: &App, area: Rect) {
    let buttons = player_buttons(app, area.width);
    if buttons.is_empty() {
        return;
    }
    let wide: usize = buttons.iter().map(|(label, ..)| label.len() + 1).sum();
    let start = (area.width as usize).saturating_sub(wide - 1) / 2;
    let mut x = area.x + start as u16;
    let mut row = vec![Span::raw(" ".repeat(start))];
    for (label, code, on) in buttons {
        let button = Rect {
            x,
            y: area.y,
            width: label.len() as u16,
            height: 1,
        };
        app.mouse.add(button.intersection(area), Spot::Key(code));
        x += button.width + 1;
        let colour = if on {
            app.palette.accent
        } else {
            app.palette.foreground
        };
        row.push(Span::styled(label, Style::default().fg(colour)));
        row.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(row)), area);
}

fn on_off(value: bool) -> &'static str {
    if value {
        "ON"
    } else {
        "OFF"
    }
}

/// Transport controls, the position within the item, and the volume. All four
/// controls are always shown; the one matching the current state is filled, so
/// the row reads as state rather than only as buttons.
fn draw_transport(frame: &mut Frame, app: &App, area: Rect) {
    let palette = app.palette;
    let player = app.shown_player();
    let state = player.map_or("", |p| p.state.as_str());
    let columns = Layout::horizontal([
        Constraint::Length(12),
        Constraint::Min(10),
        Constraint::Length(12),
    ])
    .split(area);

    let dim = Style::default().fg(palette.secondary);
    app.mouse
        .add(columns[0], Spot::Key(crossterm::event::KeyCode::Char(' ')));
    app.mouse.add(columns[1], Spot::Progress);
    // The state is what the row is for, and it is said rather than drawn as
    // buttons.
    let label = match state {
        "playing" => "PLAYING",
        "paused" => "PAUSED",
        "" => "IDLE",
        _ => "STOPPED",
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("{} ", transport(state)),
                Style::default().fg(palette.accent),
            ),
            Span::styled(
                label,
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ])),
        columns[0],
    );
    if app.braille_seek_bar {
        draw_braille_bar(frame, columns[1], progress(app), palette);
    } else {
        frame.render_widget(
            Gauge::default()
                .ratio(progress(app))
                .gauge_style(Style::default().fg(palette.accent).bg(palette.selection))
                .label(""),
            columns[1],
        );
    }
    let volume = match player {
        Some(p) if p.details["volume_muted"] == true => "  MUTED".into(),
        Some(p) => p.volume.map_or("  VOL —".into(), |v| format!("  VOL {v}")),
        None => String::new(),
    };
    frame.render_widget(Paragraph::new(volume).style(dim), columns[2]);
}

fn draw_players(frame: &mut Frame, app: &App, area: Rect) {
    app.mouse.add(area, Spot::Pane(Pane::Players));
    let palette = app.palette;
    let area =
        crate::panes::framed_pane(frame, area, palette, "PLAYERS", app.focus == Focus::Players);
    let area = draw_connection(frame, app, area);
    let items: Vec<ListItem> = app
        .players
        .iter()
        .map(|p| {
            let selected = app.selected_id.as_deref() == Some(p.id.as_str());
            ListItem::new(vec![
                Line::from(format!("{} {}", if selected { "▶" } else { " " }, p.name)),
                Line::styled(
                    format!(
                        "  {} · {}",
                        if p.available {
                            p.state.as_str()
                        } else {
                            "unavailable"
                        },
                        p.volume.map_or("volume —".into(), |v| format!("vol {v}%"))
                    ),
                    Style::default().fg(palette.secondary),
                ),
            ])
        })
        .collect();
    let len = items.len();
    let offset = app
        .mouse
        .offset(Pane::Players, len, area.height as usize / 2);
    let mut state = ListState::default().with_offset(offset).with_selected(
        (!app.players.is_empty())
            .then_some(app.player_cursor.min(app.players.len().saturating_sub(1))),
    );
    frame.render_stateful_widget(
        List::new(items)
            .highlight_style(palette.selected().fg(palette.accent))
            .highlight_symbol("› "),
        area,
        &mut state,
    );
    app.mouse.list(Pane::Players, area, state.offset(), 2, len);
}

/// Track rows: a number, the title over its artist, and a right-aligned state
/// column carrying either what the item is doing or how long it runs.
fn track_items<'a>(
    tracks: &'a [TrackView],
    among: &[usize],
    app: &App,
    numbered: bool,
    playing: &str,
    width: u16,
    selected: Option<&HashSet<String>>,
) -> Vec<ListItem<'a>> {
    let palette = app.palette;
    // The cursor takes two columns, the number four, the state column eight.
    let state_width = 8usize;
    let title_width =
        (width as usize).saturating_sub(2 + if numbered { 4 } else { 0 } + state_width);
    among
        .iter()
        .map(|&index| {
            let track = &tracks[index];
            let position = if numbered {
                format!("{:02}  ", index + 1)
            } else {
                String::new()
            };
            let state = if !playing.is_empty() && track.id == playing {
                "PLAYING".into()
            } else if track.duration > 0.0 {
                duration(track.duration)
            } else {
                String::new()
            };
            let favorite = if track.media.as_ref().is_some_and(|media| media.favorite) {
                " ♥"
            } else {
                ""
            };
            let selection = if selected.is_some_and(|selected| {
                track
                    .playable_track_uri()
                    .is_some_and(|uri| selected.contains(uri))
            }) {
                " ✓"
            } else {
                ""
            };
            let sources = track.media.as_ref().map_or(&[][..], |media| &media.sources);
            let badge =
                (app.source == crate::config::Source::Code && !sources.is_empty()).then(|| {
                    let colour = crate::source::colour(sources).unwrap_or(palette.secondary);
                    Span::styled(crate::source::code(sources), Style::default().fg(colour))
                });
            let badge_width = badge.as_ref().map_or(0, |span| span.width() + 1);
            let title_text_width = title_width
                .saturating_sub(badge_width + favorite.chars().count() + selection.chars().count());
            let title = truncate(&track.title, title_text_width);
            let mut top = vec![Span::raw(position.clone())];
            if let Some(badge) = badge {
                top.push(badge);
                top.push(Span::raw(" "));
            }
            top.push(Span::raw(format!(
                "{title:<title_text_width$}{favorite}{selection}"
            )));
            top.push(Span::styled(
                format!("{state:>state_width$}"),
                Style::default().fg(if state == "PLAYING" {
                    palette.accent
                } else {
                    palette.secondary
                }),
            ));
            let second = if app.source == crate::config::Source::Column && !sources.is_empty() {
                let label = crate::source::label(sources);
                let colour = crate::source::colour(sources).unwrap_or(palette.secondary);
                let indent = " ".repeat(position.len());
                if track.artist.is_empty() {
                    Line::from(vec![
                        Span::raw(indent),
                        Span::styled(truncate(&label, title_width), Style::default().fg(colour)),
                    ])
                } else {
                    let prefix = format!("{} · ", track.artist);
                    let fit_prefix = truncate(&prefix, title_width);
                    let rem = title_width.saturating_sub(columns(&fit_prefix));
                    Line::from(vec![
                        Span::raw(indent),
                        Span::styled(fit_prefix, Style::default().fg(palette.secondary)),
                        Span::styled(truncate(&label, rem), Style::default().fg(colour)),
                    ])
                }
            } else {
                Line::styled(
                    format!(
                        "{}{}",
                        " ".repeat(position.len()),
                        truncate(&track.artist, title_width)
                    ),
                    Style::default().fg(palette.secondary),
                )
            };
            ListItem::new(vec![Line::from(top), second])
        })
        .collect()
}

/// How many terminal columns `text` takes.
pub(crate) fn columns(text: &str) -> usize {
    ratatui::text::Span::raw(text).width()
}

/// `text` cut to at most `width` columns, ending in `…` when cut.
pub(crate) fn fit_columns(text: &str, width: usize) -> String {
    if columns(text) <= width {
        return text.to_owned();
    }
    let mut cut = String::new();
    let mut used = 1; // the ellipsis
    for c in text.chars() {
        let mut buffer = [0; 4];
        let wide = columns(c.encode_utf8(&mut buffer));
        if used + wide > width {
            break;
        }
        used += wide;
        cut.push(c);
    }
    if width > 0 {
        cut.push('…');
    }
    cut
}

fn truncate(text: &str, width: usize) -> String {
    let characters: Vec<char> = text.chars().collect();
    if characters.len() <= width {
        return text.to_owned();
    }
    characters
        .into_iter()
        .take(width.saturating_sub(1))
        .chain(['…'])
        .collect()
}

fn draw_list(
    frame: &mut Frame,
    app: &App,
    pane: Pane,
    area: Rect,
    items: Vec<ListItem>,
    among: &[usize],
    empty: &str,
) {
    let palette = app.palette;
    if items.is_empty() {
        frame.render_widget(
            Paragraph::new(empty).style(Style::default().fg(palette.secondary)),
            area,
        );
        return;
    }
    let len = items.len();
    let cursor = if pane == Pane::Queue {
        app.queue_cursor
    } else {
        app.search_cursor
    };
    let selected = among.partition_point(|index| *index < cursor).min(len - 1);
    let mut state = ListState::default()
        .with_offset(app.mouse.offset(pane, len, area.height as usize / 2))
        .with_selected(Some(selected));
    frame.render_stateful_widget(
        List::new(items)
            .highlight_style(palette.selected())
            .highlight_symbol("› "),
        area,
        &mut state,
    );
    app.mouse.some_tall(pane, area, state.offset(), 2, among);
}

/// Column headings for a track table, so the state column is readable as one.
fn columns_header(frame: &mut Frame, area: Rect, palette: Palette, numbered: bool) -> Rect {
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(area);
    let lead = if numbered { "  #   TITLE" } else { "  TITLE" };
    let width = rows[0].width as usize;
    let heading = format!("{lead:<0$}{1:>8}", width.saturating_sub(8), "STATE");
    frame.render_widget(
        Paragraph::new(heading).style(Style::default().fg(palette.secondary)),
        rows[0],
    );
    rows[1]
}

fn draw_queue(frame: &mut Frame, app: &App, area: Rect) {
    app.mouse.add(area, Spot::Pane(Pane::Queue));
    let palette = app.palette;
    let among = app.visible(Focus::Queue);
    let label = if app.filter(Focus::Queue).is_empty() {
        format!("QUEUE · {}", count(app.queue.len(), "item").to_uppercase())
    } else {
        format!("QUEUE · {} OF {}", among.len(), app.queue.len())
    };
    let focused = app.focus == Focus::Queue;
    let outer = area;
    let area = crate::panes::framed_pane(frame, outer, palette, &label, focused);
    if !app.queue.is_empty() {
        crate::panes::filter_label(frame, app, outer, Pane::Queue, focused);
    }
    let playing = app.queue_details["current_item"]["queue_item_id"]
        .as_str()
        .unwrap_or_default();
    let body = columns_header(frame, area, palette, true);
    let empty = if app.queue.is_empty() {
        "  Queue is empty or not loaded"
    } else {
        "  Nothing matches the filter. Esc clears it."
    };
    draw_list(
        frame,
        app,
        Pane::Queue,
        body,
        track_items(&app.queue, &among, app, true, playing, body.width, None),
        &among,
        empty,
    );
}

/// Why there are no search results to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Search {
    /// Nothing was searched for, or the results speak for themselves.
    #[default]
    Idle,
    /// The server has not answered this query yet.
    Waiting(String),
    /// It found nothing for this one.
    Nothing(String),
    Failed(String),
}

impl Search {
    pub fn note(&self) -> Option<String> {
        match self {
            Self::Idle => None,
            Self::Waiting(query) => Some(format!("Searching for “{query}”…")),
            Self::Nothing(query) => Some(format!(
                "Nothing found for “{query}”. Press / to change the search."
            )),
            Self::Failed(error) => Some(format!(
                "Search failed: {error}. Press / and Enter to try again."
            )),
        }
    }
}

fn draw_search(frame: &mut Frame, app: &App, area: Rect) {
    app.mouse.add(area, Spot::Pane(Pane::Search));
    let palette = app.palette;
    let among = app.visible(Focus::Search);
    let label = if app.filter(Focus::Search).is_empty() {
        format!(
            "SEARCH · {}",
            count(app.results.len(), "result").to_uppercase()
        )
    } else {
        format!("SEARCH · {} OF {}", among.len(), app.results.len())
    };
    let focused = app.focus == Focus::Search || app.editing;
    let full = format!("{BACK} · {label}");
    let outer = area;
    let area = crate::panes::framed_pane(frame, outer, palette, &full, focused);
    crate::panes::back(app, outer, Spot::Browser);
    if !app.results.is_empty() && !app.editing {
        crate::panes::filter_label(
            frame,
            app,
            outer,
            Pane::Search,
            app.focus == Focus::Search && !app.editing,
        );
    }
    let empty = if !app.results.is_empty() && among.is_empty() {
        "  Nothing matches the filter. Esc clears it.".into()
    } else {
        app.search.note().map_or_else(
            || "  / search for tracks across providers".into(),
            |note| format!("  {note}"),
        )
    };
    draw_list(
        frame,
        app,
        Pane::Search,
        area,
        track_items(
            &app.results,
            &among,
            app,
            false,
            "",
            area.width,
            Some(&app.search_selection),
        ),
        &among,
        &empty,
    );
}

pub(crate) fn progress(app: &App) -> f64 {
    if app.duration > 0.0 && app.elapsed.is_finite() && app.duration.is_finite() {
        (app.elapsed / app.duration).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(crate) fn transport(state: &str) -> &'static str {
    match state {
        "playing" => "▶",
        "paused" => "⏸",
        _ => "■",
    }
}

/// Advance the visualizer for this frame and report why it is empty when it
/// is. Bars are only ever drawn from decoded samples this process is playing.
pub(crate) fn spectrum(app: &mut App, width: u16) -> Option<String> {
    let (bars, _, _) = crate::visualizer::columns(width, app.spectrum_style);
    let now = std::time::Instant::now();
    let captured = app.spectrum.as_ref().map(|analyzer| analyzer.capture(now));
    app.visualizer.update(
        match captured {
            Some(Ok(bands)) => Some(bands),
            _ => None,
        },
        bars,
        now,
    );
    match captured {
        Some(Ok(_)) => None,
        Some(Err("no local audio")) => Some(app.silence()),
        Some(Err(reason)) => Some(reason.into()),
        None if app.speaker_elsewhere => {
            Some("another running MA-TUI is the speaker on this computer".into())
        }
        None => Some("local audio is off · MA-TUI is not a speaker this run".into()),
    }
}

/// A horizontal rule separating one band of the interface from the next.
fn rule(frame: &mut Frame, area: Rect, palette: Palette) {
    if area.height == 0 {
        return;
    }
    frame.render_widget(
        Paragraph::new("─".repeat(area.width as usize))
            .style(Style::default().fg(palette.secondary)),
        area,
    );
}

/// Label prefix for panes that navigate back.
pub(crate) const BACK: &str = "‹ Back";

pub(crate) fn heading_back(
    frame: &mut Frame,
    mouse: &crate::mouse::Mouse,
    palette: Palette,
    area: Rect,
    label: &str,
    active: bool,
    spot: Option<Spot>,
) -> Rect {
    let Some(spot) = spot else {
        return heading(frame, area, palette, label, active);
    };
    let back = Rect {
        width: (columns(BACK) as u16 + 2).min(area.width),
        height: 1.min(area.height),
        ..area
    };
    let area = heading(frame, area, palette, &format!("{BACK} · {label}"), active);
    mouse.add(back, spot);
    area
}

pub(crate) fn heading(
    frame: &mut Frame,
    area: Rect,
    palette: Palette,
    label: &str,
    active: bool,
) -> Rect {
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(area);
    // A cell grid has one type size, so the focused pane is marked by filling
    // its heading rather than enlarging it: a bar of colour is findable at a
    // glance in a way a colour change alone is not.
    let style = if active {
        palette.filled()
    } else {
        Style::default()
            .fg(palette.secondary)
            .add_modifier(Modifier::BOLD)
    };
    frame.render_widget(
        Paragraph::new(Line::styled(format!(" {label} "), style)),
        rows[0],
    );
    rows[1]
}

/// Scroll text too wide for its column, holding at each end long enough to read
/// it. Returns whether it is mid-scroll so the loop keeps drawing.
pub fn marquee(text: &str, width: usize, step: u64) -> (String, bool) {
    let characters: Vec<char> = text.chars().collect();
    if width == 0 || characters.len() <= width {
        return (text.to_owned(), false);
    }
    const HOLD: u64 = 10;
    let travel = (characters.len() - width) as u64;
    let phase = step % (travel + HOLD * 2);
    let offset = phase.saturating_sub(HOLD).min(travel) as usize;
    (
        characters[offset..offset + width].iter().collect(),
        phase < travel + HOLD * 2,
    )
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

pub fn duration(seconds: f64) -> String {
    let seconds = if seconds.is_finite() {
        seconds.max(0.0) as u64
    } else {
        0
    };
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
