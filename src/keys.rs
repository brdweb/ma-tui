//! Configurable keyboard shortcuts and the keys bound to them.
//!
//! Adapted from `@RomRider`'s keymap design: every pane matches on the default
//! key of each shortcut, and [`Keymap`] translates a pressed key into that
//! default key before dispatch. Mouse clicks call `App::act` directly so
//! rebinding keys never breaks pointer actions.

use anyhow::{bail, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    Help,
    Settings,
    Library,
    Queue,
    Filter,
    Search,
    Down,
    Up,
    Reload,
    Quit,
    PlayPause,
    Previous,
    Next,
    SeekBack,
    SeekForward,
    VolumeUp,
    VolumeDown,
    Mute,
    Stop,
    Shuffle,
    Repeat,
    Lyrics,
    FavouritePlaying,
    PreviousChapter,
    NextChapter,
    ItemMenu,
    Add,
    PlayNext,
    PlayFromHere,
    Favourite,
    Select,
    Selected,
    Details,
    Back,
    PreviousPage,
    NextPage,
    Sort,
    Remove,
    MoveDown,
    MoveUp,
    ClearQueue,
}

/// A key with modifiers. Shift is folded into the character itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Key {
    code: KeyCode,
    modifiers: KeyModifiers,
}

const fn key(code: KeyCode) -> Key {
    Key {
        code,
        modifiers: KeyModifiers::NONE,
    }
}

const fn c(char: char) -> Key {
    key(KeyCode::Char(char))
}

const fn ctrl(char: char) -> Key {
    Key {
        code: KeyCode::Char(char),
        modifiers: KeyModifiers::CONTROL,
    }
}

const GENERAL: &str = "Everywhere";
const PLAYING: &str = "Playing";
const ITEMS: &str = "Music and search";
const LISTS: &str = "Queue and your own playlists";

type Row = (
    Shortcut,
    &'static str,
    &'static str,
    &'static str,
    &'static [Key],
);

#[rustfmt::skip]
const TABLE: [Row; 41] = {
    use KeyCode::*;
    use Shortcut as S;
    [
        (S::Help, "help", "Controls and help", GENERAL, &[c('?'), key(F(1))]),
        (S::Settings, "settings", "Settings", GENERAL, &[key(F(2))]),
        (S::Library, "library", "Library", GENERAL, &[c('b'), key(F(3))]),
        (S::Queue, "queue", "Queue", GENERAL, &[key(F(4))]),
        (S::Filter, "filter", "Filter the list", GENERAL, &[key(F(5)), ctrl('f')]),
        (S::Search, "search", "Search", GENERAL, &[c('/')]),
        (S::Down, "down", "Move down, besides the arrow", GENERAL, &[c('j')]),
        (S::Up, "up", "Move up, besides the arrow", GENERAL, &[c('k')]),
        (S::Reload, "reload", "Reload", GENERAL, &[c('r')]),
        (S::Quit, "quit", "Quit", GENERAL, &[c('q')]),
        (S::PlayPause, "play_pause", "Play or pause", PLAYING, &[c(' '), c('p')]),
        (S::Previous, "previous", "Previous track", PLAYING, &[c('<'), c(',')]),
        (S::Next, "next", "Next track", PLAYING, &[c('>'), c('.'), c('n')]),
        (S::SeekBack, "seek_back", "Back 10 seconds", PLAYING, &[key(Left)]),
        (S::SeekForward, "seek_forward", "Forward 10 seconds", PLAYING, &[key(Right)]),
        (S::VolumeUp, "volume_up", "Volume up", PLAYING, &[c('+'), c('=')]),
        (S::VolumeDown, "volume_down", "Volume down", PLAYING, &[c('-')]),
        (S::Mute, "mute", "Mute", PLAYING, &[c('m')]),
        (S::Stop, "stop", "Stop", PLAYING, &[c('s')]),
        (S::Shuffle, "shuffle", "Shuffle", PLAYING, &[c('z')]),
        (S::Repeat, "repeat", "Repeat: off, all, one", PLAYING, &[c('l')]),
        (S::Lyrics, "lyrics", "Lyrics", PLAYING, &[c('L')]),
        (S::FavouritePlaying, "favourite_playing", "Favourite the playing track", PLAYING, &[c('F')]),
        (S::PreviousChapter, "previous_chapter", "Previous chapter", PLAYING, &[c('(')]),
        (S::NextChapter, "next_chapter", "Next chapter", PLAYING, &[c(')')]),
        (S::ItemMenu, "item_menu", "Menu of the item", ITEMS, &[c('P')]),
        (S::Add, "add", "Add to the queue", ITEMS, &[c('a')]),
        (S::PlayNext, "play_next", "Play next", ITEMS, &[c('N')]),
        (S::PlayFromHere, "play_from_here", "Play an album or playlist from here", ITEMS, &[c('H')]),
        (S::Favourite, "favourite", "Favourite", ITEMS, &[c('f')]),
        (S::Select, "select", "Select a track", ITEMS, &[c('x')]),
        (S::Selected, "selected", "Play or add the selected tracks", ITEMS, &[c('A')]),
        (S::Details, "details", "Details of a podcast or audiobook", ITEMS, &[c('i')]),
        (S::Back, "back", "Back", ITEMS, &[key(Backspace)]),
        (S::PreviousPage, "previous_page", "Previous 100 items", ITEMS, &[c('[')]),
        (S::NextPage, "next_page", "Next 100 items", ITEMS, &[c(']')]),
        (S::Sort, "sort", "Sort", ITEMS, &[c('o')]),
        (S::Remove, "remove", "Remove the item", LISTS, &[key(Delete)]),
        (S::MoveDown, "move_down", "Move the item down", LISTS, &[c('J')]),
        (S::MoveUp, "move_up", "Move the item up", LISTS, &[c('K')]),
        (S::ClearQueue, "clear_queue", "Clear the queue and stop", LISTS, &[c('c')]),
    ]
};

pub const COUNT: usize = TABLE.len();

impl Shortcut {
    pub fn all() -> impl Iterator<Item = Self> {
        TABLE.iter().map(|row| row.0)
    }

    pub fn from_index(index: usize) -> Option<Self> {
        TABLE.get(index).map(|row| row.0)
    }

    pub fn label(self) -> &'static str {
        TABLE[self as usize].2
    }

    pub fn section(self) -> &'static str {
        TABLE[self as usize].3
    }

    pub fn defaults(self) -> &'static [Key] {
        TABLE[self as usize].4
    }
}

const NAMED: [(&str, KeyCode); 14] = [
    ("Space", KeyCode::Char(' ')),
    ("Left", KeyCode::Left),
    ("Right", KeyCode::Right),
    ("Up", KeyCode::Up),
    ("Down", KeyCode::Down),
    ("Home", KeyCode::Home),
    ("End", KeyCode::End),
    ("PageUp", KeyCode::PageUp),
    ("PageDown", KeyCode::PageDown),
    ("Insert", KeyCode::Insert),
    ("Delete", KeyCode::Delete),
    ("Backspace", KeyCode::Backspace),
    ("Enter", KeyCode::Enter),
    ("Tab", KeyCode::Tab),
];

const MODIFIERS: [(&str, KeyModifiers); 3] = [
    ("Ctrl-", KeyModifiers::CONTROL),
    ("Alt-", KeyModifiers::ALT),
    ("Shift-", KeyModifiers::SHIFT),
];

impl Key {
    /// Normalize terminal key reports into a canonical representation.
    pub fn of(event: KeyEvent) -> Self {
        let known = KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT;
        let mut modifiers = event.modifiers & known;
        let code = match event.code {
            KeyCode::Char(char) => {
                modifiers -= KeyModifiers::SHIFT;
                KeyCode::Char(if modifiers.contains(KeyModifiers::CONTROL) {
                    char.to_ascii_lowercase()
                } else {
                    char
                })
            }
            code => code,
        };
        Self { code, modifiers }
    }

    fn event(self) -> KeyEvent {
        KeyEvent::new(self.code, self.modifiers)
    }

    /// Keys reserved for navigation or terminal control that cannot be rebound.
    pub fn reserved(self) -> bool {
        if self == ctrl('c') {
            return true;
        }
        match self.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Tab | KeyCode::BackTab => true,
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Home
            | KeyCode::End
            | KeyCode::PageUp
            | KeyCode::PageDown => self.modifiers.is_empty(),
            KeyCode::Char(char) => char.is_control(),
            KeyCode::F(_)
            | KeyCode::Left
            | KeyCode::Right
            | KeyCode::Insert
            | KeyCode::Delete
            | KeyCode::Backspace => false,
            _ => true,
        }
    }
}

impl std::fmt::Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        for (name, modifier) in MODIFIERS {
            if self.modifiers.contains(modifier) {
                f.write_str(name)?;
            }
        }
        if let Some((name, _)) = NAMED.iter().find(|(_, code)| *code == self.code) {
            return f.write_str(name);
        }
        match self.code {
            KeyCode::Char(char) if self.modifiers.contains(KeyModifiers::CONTROL) => {
                write!(f, "{}", char.to_ascii_uppercase())
            }
            code => write!(f, "{code}"),
        }
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        key.to_string()
    }
}

impl TryFrom<String> for Key {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let mut rest = text.as_str();
        let mut modifiers = KeyModifiers::NONE;
        while let Some((name, modifier)) = MODIFIERS
            .iter()
            .find(|(name, _)| rest.len() > name.len() && rest.starts_with(name))
        {
            modifiers |= *modifier;
            rest = &rest[name.len()..];
        }
        let mut chars = rest.chars();
        let code = match (chars.next(), chars.next()) {
            (Some(char), None) => {
                let shift = modifiers.contains(KeyModifiers::SHIFT);
                if shift && !char.is_ascii_alphabetic() {
                    return Err("Write the character that Shift makes");
                }
                KeyCode::Char(if shift {
                    char.to_ascii_uppercase()
                } else {
                    char
                })
            }
            _ => match NAMED.iter().find(|(name, _)| *name == rest) {
                Some((_, code)) => *code,
                None => rest
                    .strip_prefix('F')
                    .and_then(|number| number.parse().ok())
                    .map(KeyCode::F)
                    .ok_or("Unknown key")?,
            },
        };
        Ok(Self::of(KeyEvent::new(code, modifiers)))
    }
}

/// Where a key is pressed, outside text input fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Panes,
    Menu,
    Details,
}

impl Place {
    fn has(self, shortcut: Shortcut) -> bool {
        use Shortcut::*;
        match self {
            Self::Panes => true,
            Self::Menu => matches!(shortcut, Up | Down | Help),
            Self::Details => matches!(shortcut, Up | Down | Lyrics | Details),
        }
    }

    fn keeps(self, key: Key) -> bool {
        match self {
            Self::Panes => false,
            Self::Menu => [c('/'), c('q')].contains(&key),
            Self::Details => [c('q'), c('t'), c(' '), self::key(KeyCode::Backspace)].contains(&key),
        }
    }
}

/// Customized shortcut bindings; only overrides from defaults are stored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Keymap(BTreeMap<Shortcut, Vec<Key>>);

impl Keymap {
    pub fn is_default(&self) -> bool {
        self.0.is_empty()
    }

    pub fn is_changed(&self, shortcut: Shortcut) -> bool {
        self.keys(shortcut) != shortcut.defaults()
    }

    pub fn keys(&self, shortcut: Shortcut) -> Vec<Key> {
        if let Some(keys) = self.0.get(&shortcut) {
            return keys.clone();
        }
        let free = |key: &&Key| !self.0.values().any(|keys| keys.contains(key));
        shortcut.defaults().iter().filter(free).copied().collect()
    }

    pub fn owner(&self, key: Key) -> Option<Shortcut> {
        Shortcut::all().find(|shortcut| self.keys(*shortcut).contains(&key))
    }

    /// Assign `keys` to `shortcut`, removing them from any other shortcut.
    /// Rejects changes that would leave `Settings` without a key.
    pub fn set(&mut self, shortcut: Shortcut, keys: Vec<Key>) -> Result<(), &'static str> {
        let mut new = self.clone();
        for others in new.0.values_mut() {
            others.retain(|key| !keys.contains(key));
        }
        new.0.insert(shortcut, keys);
        let changed: Vec<Shortcut> = new.0.keys().copied().collect();
        for shortcut in changed {
            let mut without = new.clone();
            without.0.remove(&shortcut);
            if without.keys(shortcut) == new.keys(shortcut) {
                new = without;
            }
        }
        if new.keys(Shortcut::Settings).is_empty() {
            return Err("Settings must keep at least one key");
        }
        *self = new;
        Ok(())
    }

    pub fn reset(&mut self, shortcut: Shortcut) -> Result<(), &'static str> {
        self.set(shortcut, shortcut.defaults().to_vec())
    }

    pub fn reset_all(&mut self) {
        self.0.clear();
    }

    /// Validate a deserialized `[keys]` table.
    pub fn check(&self) -> Result<()> {
        let mut seen: Vec<Key> = Vec::new();
        for (shortcut, keys) in &self.0 {
            let name = TABLE[*shortcut as usize].1;
            for key in keys {
                if key.reserved() {
                    bail!("A key of the shortcut \"{name}\" cannot be changed");
                }
                if seen.contains(key) {
                    bail!("A key of the shortcut \"{name}\" is assigned more than once");
                }
                seen.push(*key);
            }
        }
        if self.keys(Shortcut::Settings).is_empty() {
            bail!("The shortcut \"settings\" needs a key");
        }
        Ok(())
    }

    /// Translate a pressed key into the default key of its bound shortcut.
    /// Returns `None` if the key is unbound in `place`.
    pub fn translate(&self, event: KeyEvent, place: Place) -> Option<KeyEvent> {
        let key = Key::of(event);
        if key.reserved() || place.keeps(key) {
            return Some(event);
        }
        if let Some(shortcut) = self.owner(key).filter(|shortcut| place.has(*shortcut)) {
            return Some(shortcut.defaults()[0].event());
        }
        let known = Shortcut::all()
            .filter(|shortcut| place.has(*shortcut))
            .any(|shortcut| shortcut.defaults().contains(&key));
        (place != Place::Panes && !known).then_some(event)
    }

    pub fn name(&self, shortcut: Shortcut) -> Option<String> {
        self.keys(shortcut).first().map(Key::to_string)
    }

    pub fn names(&self, shortcut: Shortcut) -> String {
        let keys: Vec<String> = self.keys(shortcut).iter().map(Key::to_string).collect();
        if keys.is_empty() {
            return "—".into();
        }
        keys.join("  ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_ordered_and_defaults_have_no_duplicates_or_reserved_keys() {
        let mut seen = Vec::new();
        for (index, row) in TABLE.iter().enumerate() {
            assert_eq!(row.0 as usize, index, "{}", row.1);
            let name = toml::Value::try_from(row.0).unwrap();
            assert_eq!(name.as_str(), Some(row.1));
            for key in row.4 {
                assert!(!key.reserved() && !seen.contains(key), "{key}");
                seen.push(*key);
            }
        }
    }

    #[test]
    fn keys_parse_and_display_round_trip() {
        for text in [
            "q",
            "Q",
            "-",
            "+",
            "Space",
            "F12",
            "Ctrl-F",
            "Ctrl--",
            "Alt-x",
            "Ctrl-Alt-X",
            "Shift-Left",
            "Ctrl-Space",
            "Delete",
        ] {
            let key = Key::try_from(text.to_owned()).unwrap();
            assert_eq!(key.to_string(), text);
        }
        assert_eq!(
            Key::try_from("Shift-j".to_owned()),
            Key::try_from("J".to_owned())
        );
        for bad in ["", "Ctrl-", "Nonsense", "Fx", "Shift-1"] {
            assert!(Key::try_from(bad.to_owned()).is_err(), "{bad}");
        }
    }

    #[test]
    fn rebinding_translates_new_key_and_blocks_old_default() {
        let mut map = Keymap::default();
        let alt_q = Key::try_from("Alt-q".to_owned()).unwrap();
        map.set(Shortcut::Quit, vec![alt_q]).unwrap();
        assert_eq!(
            map.translate(
                KeyEvent::new(KeyCode::Char('q'), KeyModifiers::ALT),
                Place::Panes
            ),
            Some(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE))
        );
        assert_eq!(
            map.translate(
                KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
                Place::Panes
            ),
            None
        );
        assert!(map.set(Shortcut::Settings, vec![]).is_err());
    }
}
