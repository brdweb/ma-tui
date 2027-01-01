//! Narrowing a list that is already loaded to what contains some text.
//!
//! The lists themselves stay whole and a cursor stays an index into all of
//! its list. Rows that do not match are only skipped, when drawing and when
//! moving, so nothing that acts on a row has to know about the filter. A
//! library listing comes in pages and is filtered by the server instead: see
//! `Browser::filtering`.
use crate::{
    config::Layout,
    music::{Page, Target},
    ui::{Action, App, Focus},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const LIMIT: usize = 128;

/// Lower case and without the accents of the Latin alphabets, so that what is
/// easy to type finds what is not.
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à'..='å' => 'a',
            'ç' => 'c',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ñ' => 'n',
            'ò'..='ö' | 'ø' => 'o',
            'ù'..='ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c => c,
        })
        .collect()
}

impl App {
    /// The filter of a pane, empty when it has none.
    pub fn filter(&self, focus: Focus) -> &str {
        match focus {
            Focus::Queue => &self.queue_filter,
            Focus::Search => &self.result_filter,
            Focus::Music => &self.music.page.filter,
            Focus::Players | Focus::Library => "",
        }
    }

    fn filter_mut(&mut self) -> &mut String {
        match self.focus {
            Focus::Queue => &mut self.queue_filter,
            Focus::Search => &mut self.result_filter,
            _ => &mut self.music.page.filter,
        }
    }

    fn library(&self) -> Option<&Page> {
        let page = &self.music.page;
        std::iter::once(page)
            .chain(self.music.history.first())
            .find(|page| page.target == Target::Home)
    }

    /// The entries of a pane that its filter leaves, by their index in the
    /// whole list.
    pub fn visible(&self, focus: Focus) -> Vec<usize> {
        let len = match focus {
            Focus::Players => self.players.len(),
            Focus::Queue => self.queue.len(),
            Focus::Search => self.results.len(),
            Focus::Music => self.music.page.items.len(),
            Focus::Library => self.library().map_or(0, |page| page.items.len()),
        };
        let filter = fold(self.filter(focus));
        let words: Vec<_> = filter.split_whitespace().collect();
        if words.is_empty() {
            return (0..len).collect();
        }
        let matches = |index: &usize| {
            let text = if focus == Focus::Music {
                let item = &self.music.page.items[*index];
                // Of other items than tracks the details say who it is by.
                let by = if item.artist.is_empty() && item.kind != "folder" {
                    &item.detail
                } else {
                    &item.artist
                };
                format!("{} {by} {}", item.title, item.album)
            } else {
                let list = if focus == Focus::Queue {
                    &self.queue
                } else {
                    &self.results
                };
                let track = &list[*index];
                let media = track.media.as_ref();
                let title = media.map_or(&track.title, |media| &media.title);
                let album = media.map_or("", |media| &media.album);
                format!("{title} {} {album}", track.artist)
            };
            let text = fold(&text);
            words.iter().all(|word| text.contains(word))
        };
        (0..len).filter(matches).collect()
    }

    fn cursor(&mut self, focus: Focus) -> Option<&mut usize> {
        Some(match focus {
            Focus::Players => &mut self.player_cursor,
            Focus::Queue => &mut self.queue_cursor,
            Focus::Search => &mut self.search_cursor,
            Focus::Music => &mut self.music.page.cursor,
            Focus::Library => &mut self.music.library_mut()?.cursor,
        })
    }

    /// Bring cursors that are on a hidden row to the next one shown. A list
    /// can also change under its filter.
    pub fn settle(&mut self) {
        for focus in [Focus::Queue, Focus::Search, Focus::Music] {
            if self.filter(focus).is_empty() {
                continue;
            }
            let rows = self.visible(focus);
            if let Some(cursor) = self.cursor(focus) {
                let next = rows.iter().find(|row| **row >= *cursor);
                if let Some(row) = next.or(rows.last()) {
                    *cursor = *row;
                }
            }
        }
    }

    /// Move the cursor of a pane by what is shown of it, `by` rows down or up.
    pub fn step(&mut self, focus: Focus, by: isize) {
        self.settle();
        let mut rows = self.visible(focus);
        if focus == Focus::Search && self.layout != Layout::Custom {
            let panel = self.search_panel();
            if !panel.is_empty() {
                rows.retain(|row| panel.contains(row));
            }
        }
        if let Some(cursor) = self.cursor(focus) {
            let at = rows.partition_point(|row| row < cursor);
            let to = at.saturating_add_signed(by);
            if let Some(row) = rows.get(to).or(rows.last()) {
                *cursor = *row;
            }
        }
    }

    /// Start typing the filter of the pane in use, or of the table when that
    /// pane is not one that can be filtered.
    pub fn start_filter(&mut self) -> Action {
        let at_home = self.music.page.target == Target::Home;
        let searching = [self.focus, self.content].contains(&Focus::Search);
        let library = matches!(self.music.page.target, Target::Library { .. });
        let focus = if self.showing_queue() {
            Focus::Queue
        } else if searching {
            Focus::Search
        } else if at_home && self.layout != Layout::Custom {
            Focus::Queue
        } else {
            Focus::Music
        };
        if focus == Focus::Music && library {
            self.focus = focus;
            self.content = focus;
            self.music.start_filter();
        } else if self.visible(focus).is_empty() && self.filter(focus).is_empty() {
            self.status = "Nothing to filter here".into();
        } else {
            self.focus = focus;
            if focus != Focus::Queue {
                self.content = focus;
            }
            self.narrowing = true;
        }
        Action::None
    }

    /// Remove the filter of the pane in use.
    pub fn clear_filter(&mut self) {
        self.narrowing = false;
        self.filter_mut().clear();
    }

    /// The keys a filter takes. `None` leaves the key to the pane.
    pub(crate) fn filter_key(&mut self, key: KeyEvent) -> Option<Action> {
        let trigger = key.code == KeyCode::F(5)
            || (matches!(key.code, KeyCode::Char('f' | 'F'))
                && key.modifiers.contains(KeyModifiers::CONTROL));
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if self.narrowing {
            match key.code {
                KeyCode::Enter => self.narrowing = false,
                _ if trigger => self.narrowing = false,
                KeyCode::Esc => self.clear_filter(),
                KeyCode::Backspace => {
                    self.filter_mut().pop();
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.filter_mut().clear();
                }
                KeyCode::Char(c) if plain && !c.is_control() => {
                    let filter = self.filter_mut();
                    if filter.len() + c.len_utf8() <= LIMIT {
                        filter.push(c);
                    }
                }
                // The list can be moved through while typing.
                KeyCode::Up
                | KeyCode::Down
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Home
                | KeyCode::End => return None,
                KeyCode::Tab | KeyCode::BackTab => {
                    self.narrowing = false;
                    return None;
                }
                _ => {}
            }
            self.settle();
            return Some(Action::None);
        }
        if trigger {
            return Some(self.start_filter());
        }
        if self.filter(self.focus).is_empty() {
            return None;
        }
        if key.code == KeyCode::Esc {
            self.clear_filter();
            return Some(Action::None);
        }
        // With every row hidden there is none for these to act on.
        let acts = matches!(
            key.code,
            KeyCode::Enter
                | KeyCode::Delete
                | KeyCode::Char('P' | 'a' | 'N' | 'f' | 'x' | 'i' | 'H' | 'J' | 'K')
        );
        if acts && self.visible(self.focus).is_empty() {
            self.status = "Nothing matches the filter".into();
            return Some(Action::None);
        }
        None
    }

    pub(crate) fn paste_filter(&mut self, text: &str) {
        if !crate::ui::append_paste(self.filter_mut(), text, LIMIT) {
            self.status = "Paste exceeds the filter's 128-byte limit".into();
        }
        self.settle();
    }
}
