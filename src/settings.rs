use crate::{
    api::ApiClient,
    config::{
        AlbumArt, Config, Layout as Arrangement, LibraryEntry, Source, Spectrum, StreamFormat,
        TrackAction,
    },
    mouse::{Mouse, Spot},
    theme::{CustomColors, Palette},
    ui::{Action, App},
};
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
    Frame,
};
use std::path::Path;

/// The fields, in the order the arrows visit them.
pub const SERVER: usize = 0;
pub const USERNAME: usize = 1;
pub const PASSWORD: usize = 2;
pub const TOKEN: usize = 3;
pub const NAME: usize = 4;
pub const SPEAKER: usize = 5;
pub const DEVICE: usize = 6;
pub const VOLUME: usize = 7;
pub const REMEMBER: usize = 8;
pub const FORMAT: usize = 9;
pub const TRACK: usize = 10;
pub const MPRIS: usize = 11;
pub const NOTIFICATIONS: usize = 12;
pub const AUDIO_DETAILS: usize = 13;
pub const ARRANGEMENT: usize = 14;
pub const ART: usize = 15;
pub const SPECTRUM: usize = 16;
pub const SOURCE: usize = 17;
pub const BRAILLE_SEEK_BAR: usize = 18;
pub const PLAYER_BUTTONS: usize = 19;
pub const HINTS: usize = 20;
pub const MOUSE: usize = 21;
pub const CONFIRM: usize = 22;
pub const MODAL_POPUPS: usize = 23;
pub const CHECK_UPDATES: usize = 24;
/// The first of the library's entries, which are a field each.
pub const LIBRARY: usize = 25;
/// Custom colors stored in `~/.config/ma-tui/colors.toml`.
pub const COLORS: usize = LIBRARY + LibraryEntry::ALL.len();
pub const COLOR_BACKGROUND: usize = COLORS;
pub const COLOR_FOREGROUND: usize = COLORS + 1;
pub const COLOR_ACCENT: usize = COLORS + 2;
pub const COLOR_SECONDARY: usize = COLORS + 3;
pub const COLOR_SELECTION: usize = COLORS + 4;
pub const SAVE: usize = COLORS + 5;
const FIELDS: usize = SAVE + 1;
const TAB_GENERAL: usize = FIELDS;
const TAB_SHORTCUTS: usize = FIELDS + 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    General,
    Shortcuts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureMode {
    Replace,
    Add,
}

/// Each box and the fields in it.
const BOXES: [(&str, std::ops::Range<usize>); 6] = [
    ("Connection", SERVER..NAME),
    ("This computer as a speaker", NAME..TRACK),
    ("Playback", TRACK..ARRANGEMENT),
    ("Appearance", ARRANGEMENT..LIBRARY),
    ("Shown in the library", LIBRARY..COLORS),
    ("Colors", COLORS..SAVE),
];

const LABELS: [&str; SAVE] = [
    "Server URL",
    "Username",
    "Password",
    "Profile token",
    "Speaker name",
    "Use as a speaker",
    "Audio output",
    "Startup volume",
    "Remember volume",
    "Stream format",
    "Enter/double-click",
    "Media keys",
    "Notifications",
    "Audio details",
    "Layout",
    "Album art",
    "Spectrum",
    "Music source",
    "Braille seek bar",
    "Player buttons",
    "Key hints",
    "Mouse",
    "Ask before quitting",
    "Modal popups",
    "Check for updates",
    "Continue listening",
    "Unplayed podcasts",
    "Recently added",
    "Recently played",
    "Playlists",
    "Albums",
    "Artists",
    "Tracks",
    "Radio",
    "Podcasts",
    "Audiobooks",
    "Favorite tracks",
    "Favorite albums",
    "Favorite artists",
    "Favorite playlists",
    "Favorite radio",
    "Browse providers",
    "Background",
    "Foreground",
    "Accent",
    "Secondary",
    "Selection",
];
/// The column the values start in.
const LABEL: usize = 21;

pub struct Settings {
    pub config: Config,
    pub username: String,
    pub password: String,
    pub token: String,
    pub colors: CustomColors,
    pub tab: SettingsTab,
    pub field: usize,
    pub shortcut: usize,
    capturing: Option<CaptureMode>,
    pub busy: bool,
    pub message: String,
    /// The audio outputs by id and name, once they are listed.
    pub devices: Option<Vec<(String, String)>>,
    /// The server there is a login for, which blank credentials keep.
    pub saved: Option<String>,
}

/// How many columns the library's entries take in a box this wide.
fn library_columns(width: u16) -> usize {
    if width >= 100 {
        4
    } else if width >= 72 {
        3
    } else {
        2
    }
}

/// The value after or before `value`, going round.
fn cycle<T: Copy + PartialEq>(value: &mut T, all: &[T], forward: bool) {
    let at = all.iter().position(|one| one == value).unwrap_or(0);
    let step = if forward { 1 } else { all.len() - 1 };
    *value = all[(at + step) % all.len()];
}

/// The end of `text`, where the typing happens, in at most `width` columns.
fn tail(text: &str, width: usize) -> String {
    if crate::ui::columns(text) <= width {
        return text.to_owned();
    }
    let mut start = text.len();
    let mut used = 1; // the ellipsis
    for (at, c) in text.char_indices().rev() {
        used += crate::ui::columns(&text[at..at + c.len_utf8()]);
        if used > width {
            break;
        }
        start = at;
    }
    format!("…{}", &text[start..])
}

fn on_off(value: bool) -> String {
    if value { "on" } else { "off" }.into()
}

impl Settings {
    /// The text a field edits, if it is a text field.
    fn text(&mut self) -> Option<&mut String> {
        Some(match self.field {
            SERVER => &mut self.config.server,
            USERNAME => &mut self.username,
            PASSWORD => &mut self.password,
            TOKEN => &mut self.token,
            NAME => &mut self.config.player_name,
            COLOR_BACKGROUND => &mut self.colors.background,
            COLOR_FOREGROUND => &mut self.colors.foreground,
            COLOR_ACCENT => &mut self.colors.accent,
            COLOR_SECONDARY => &mut self.colors.secondary,
            COLOR_SELECTION => &mut self.colors.selection,
            _ => return None,
        })
    }

    pub fn paste(&mut self, text: &str) {
        if self.busy {
            return;
        }
        let Some(value) = self.text() else {
            return;
        };
        if !crate::ui::append_paste(value, text, 4096) {
            self.message = "Paste exceeds this field's 4096-byte limit; nothing inserted".into();
        }
    }

    pub fn new(config: Config) -> Self {
        Self {
            config,
            username: String::new(),
            password: String::new(),
            token: String::new(),
            colors: CustomColors::default(),
            tab: SettingsTab::General,
            field: SERVER,
            shortcut: 0,
            capturing: None,
            busy: false,
            message: String::new(),
            devices: None,
            saved: None,
        }
    }

    /// Whether saving keeps the login there already is. Nothing about the
    /// connection changes then, so there is nothing to test either.
    pub fn keeps_login(&self) -> bool {
        self.saved.as_ref() == Some(&self.config.server)
            && self.username.is_empty()
            && self.password.is_empty()
            && self.token.is_empty()
    }

    /// Change the selected choice. False if the field is not one.
    fn step(&mut self, forward: bool) -> bool {
        let config = &mut self.config;
        match self.field {
            SPEAKER => config.local_playback = !config.local_playback,
            DEVICE => {
                // Without the list a step would only lose the saved device.
                let Some(devices) = &self.devices else {
                    return true;
                };
                let mut all = vec![None];
                all.extend(devices.iter().map(|device| Some(&device.0)));
                let mut device = config.device_id.as_ref();
                cycle(&mut device, &all, forward);
                config.device_id = device.cloned();
            }
            VOLUME => {
                config.volume = if forward {
                    config.volume.saturating_add(5).min(100)
                } else {
                    config.volume.saturating_sub(5)
                }
            }
            REMEMBER => config.remember_volume = !config.remember_volume,
            FORMAT => cycle(
                &mut config.stream_format,
                &[
                    StreamFormat::Pcm16,
                    StreamFormat::Pcm24,
                    StreamFormat::Flac,
                    StreamFormat::Opus,
                ],
                forward,
            ),
            TRACK => cycle(
                &mut config.track_action,
                &[
                    TrackAction::Menu,
                    TrackAction::Play,
                    TrackAction::PlayFromHere,
                    TrackAction::PlayNext,
                    TrackAction::AddToQueue,
                ],
                forward,
            ),
            MPRIS => config.mpris = !config.mpris,
            NOTIFICATIONS => config.notifications = !config.notifications,
            AUDIO_DETAILS => config.audio_details = !config.audio_details,
            ARRANGEMENT => {
                if config.custom_layout.is_some() {
                    cycle(
                        &mut config.layout,
                        &[
                            Arrangement::Classic,
                            Arrangement::Panes,
                            Arrangement::Custom,
                        ],
                        forward,
                    );
                } else {
                    cycle(
                        &mut config.layout,
                        &[Arrangement::Classic, Arrangement::Panes],
                        forward,
                    );
                }
            }
            ART => cycle(
                &mut config.album_art,
                &[
                    AlbumArt::Auto,
                    AlbumArt::Kitty,
                    AlbumArt::Sixel,
                    AlbumArt::Blocks,
                    AlbumArt::Off,
                ],
                forward,
            ),
            SPECTRUM => cycle(
                &mut config.spectrum,
                &[Spectrum::Braille, Spectrum::Blocks, Spectrum::Off],
                forward,
            ),
            SOURCE => cycle(
                &mut config.source,
                &[Source::Column, Source::Code, Source::Off],
                forward,
            ),
            BRAILLE_SEEK_BAR => config.braille_seek_bar = !config.braille_seek_bar,
            PLAYER_BUTTONS => config.player_buttons = !config.player_buttons,
            HINTS => config.key_hints = !config.key_hints,
            MOUSE => config.mouse = !config.mouse,
            CONFIRM => config.confirm_quit = !config.confirm_quit,
            MODAL_POPUPS => config.modal_popups = !config.modal_popups,
            CHECK_UPDATES => config.check_updates = !config.check_updates,
            LIBRARY..COLORS => {
                let entry = LibraryEntry::ALL[self.field - LIBRARY];
                let hidden = &mut config.library_hidden;
                if hidden.contains(&entry) {
                    hidden.retain(|one| *one != entry);
                } else {
                    hidden.push(entry);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn key(&mut self, key: KeyEvent) -> Action {
        if let Some(mode) = self.capturing {
            if key.code == KeyCode::Esc {
                self.capturing = None;
                self.message.clear();
                return Action::None;
            }
            let pressed = crate::keys::Key::of(key);
            self.capturing = None;
            if pressed.reserved() {
                self.message = "That key is reserved and cannot be bound".into();
                return Action::None;
            }
            let Some(shortcut) = crate::keys::Shortcut::from_index(self.shortcut) else {
                return Action::None;
            };
            let previous_owner = self
                .config
                .keys
                .owner(pressed)
                .filter(|owner| *owner != shortcut);
            let mut keys = match mode {
                CaptureMode::Replace => vec![pressed],
                CaptureMode::Add => {
                    let mut existing = self.config.keys.keys(shortcut);
                    if !existing.contains(&pressed) {
                        existing.push(pressed);
                    }
                    existing
                }
            };
            keys.dedup();
            match self.config.keys.set(shortcut, keys) {
                Ok(()) => {
                    self.message = match previous_owner {
                        Some(other) => format!("Moved {pressed} from {}", other.label()),
                        None => format!("Bound {pressed} to {}", shortcut.label()),
                    };
                }
                Err(msg) => self.message = msg.into(),
            }
            return Action::None;
        }
        if key.code == KeyCode::Esc {
            return Action::CloseSettings;
        }
        if self.busy {
            return Action::None;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && matches!(key.code, KeyCode::Left | KeyCode::Right) {
            self.tab = match self.tab {
                SettingsTab::General => SettingsTab::Shortcuts,
                SettingsTab::Shortcuts => SettingsTab::General,
            };
            self.message.clear();
            return Action::None;
        }
        if self.tab == SettingsTab::Shortcuts {
            return self.shortcut_key(key, control);
        }
        match key.code {
            KeyCode::Char('s') if control => return self.save(),
            KeyCode::Down => self.field = (self.field + 1) % FIELDS,
            KeyCode::Up => self.field = (self.field + FIELDS - 1) % FIELDS,
            KeyCode::Tab => self.next_box(true),
            KeyCode::BackTab => self.next_box(false),
            KeyCode::Enter if self.field == SAVE => return self.save(),
            KeyCode::Char(' ') | KeyCode::Enter | KeyCode::Right if self.step(true) => {}
            KeyCode::Left if self.step(false) => {}
            KeyCode::Enter => self.field += 1,
            _ => {
                let Some(value) = self.text() else {
                    return Action::None;
                };
                match key.code {
                    KeyCode::Backspace => {
                        value.pop();
                    }
                    KeyCode::Char('u') if control => value.clear(),
                    KeyCode::Char(c) if !control && !c.is_control() && value.len() < 4096 => {
                        value.push(c)
                    }
                    _ => {}
                }
            }
        }
        Action::None
    }

    fn shortcut_key(&mut self, key: KeyEvent, control: bool) -> Action {
        let count = crate::keys::COUNT;
        let last = count.saturating_sub(1);
        match key.code {
            KeyCode::Char('s') if control => return self.save(),
            KeyCode::Down => self.shortcut = (self.shortcut + 1) % count,
            KeyCode::Up => self.shortcut = (self.shortcut + count - 1) % count,
            KeyCode::PageDown => self.shortcut = (self.shortcut + 10).min(last),
            KeyCode::PageUp => self.shortcut = self.shortcut.saturating_sub(10),
            KeyCode::Home => self.shortcut = 0,
            KeyCode::End => self.shortcut = last,
            KeyCode::Enter => {
                self.capturing = Some(CaptureMode::Replace);
                self.message = "Press a new key (Esc cancels)".into();
            }
            KeyCode::Char('a') if !control => {
                self.capturing = Some(CaptureMode::Add);
                self.message = "Press a key to add (Esc cancels)".into();
            }
            KeyCode::Delete | KeyCode::Backspace => {
                if let Some(shortcut) = crate::keys::Shortcut::from_index(self.shortcut) {
                    let mut keys = self.config.keys.keys(shortcut);
                    if keys.pop().is_some() {
                        match self.config.keys.set(shortcut, keys) {
                            Ok(()) => self.message = format!("Updated {}", shortcut.label()),
                            Err(msg) => self.message = msg.into(),
                        }
                    }
                }
            }
            KeyCode::Char('r') if !control => {
                if let Some(shortcut) = crate::keys::Shortcut::from_index(self.shortcut) {
                    match self.config.keys.reset(shortcut) {
                        Ok(()) => self.message = format!("Reset {}", shortcut.label()),
                        Err(msg) => self.message = msg.into(),
                    }
                }
            }
            KeyCode::Char('R') if !control => {
                self.config.keys.reset_all();
                self.message = "Reset all shortcuts to defaults".into();
            }
            _ => {}
        }
        Action::None
    }

    /// Go to the first field of the next box or the one before. The button
    /// counts as the last.
    fn next_box(&mut self, forward: bool) {
        let starts = BOXES.map(|(_, fields)| fields.start);
        let at = starts.iter().rposition(|start| *start <= self.field);
        let at = if self.field == SAVE {
            starts.len()
        } else {
            at.unwrap_or(0)
        };
        let count = starts.len() + 1;
        let to = (at + if forward { 1 } else { count - 1 }) % count;
        self.field = starts.get(to).copied().unwrap_or(SAVE);
    }

    fn save(&mut self) -> Action {
        self.field = SAVE;
        Action::SaveSettings
    }

    /// Act on a click. The wheel changes the choice under the pointer, but
    /// only of the selected field, so passing over the form alters nothing.
    pub fn mouse(&mut self, spot: Spot, wheel: bool) -> Option<Action> {
        if spot == Spot::Key(KeyCode::Esc) && !wheel {
            return Some(Action::CloseSettings);
        }
        if self.busy {
            return None;
        }
        match spot {
            Spot::Setting(TAB_GENERAL) if !wheel => {
                self.tab = SettingsTab::General;
                self.capturing = None;
            }
            Spot::Setting(TAB_SHORTCUTS) if !wheel => {
                self.tab = SettingsTab::Shortcuts;
                self.capturing = None;
            }
            Spot::Setting(SAVE) if !wheel => return Some(self.save()),
            Spot::Setting(field) if !wheel => self.field = field,
            Spot::Step(field, forward) if !wheel || self.field == field => {
                self.field = field;
                self.step(forward);
            }
            _ => return None,
        }
        Some(Action::None)
    }

    fn value(&self, field: usize) -> String {
        let config = &self.config;
        let masked = |secret: &str| "•".repeat(secret.chars().count().min(40));
        match field {
            SERVER => config.server.clone(),
            USERNAME => self.username.clone(),
            PASSWORD => masked(&self.password),
            TOKEN => masked(&self.token),
            NAME => config.player_name.clone(),
            SPEAKER => on_off(config.local_playback),
            DEVICE => match &config.device_id {
                None => "System default".into(),
                Some(id) => match &self.devices {
                    None => "Looking for outputs…".into(),
                    Some(devices) => devices
                        .iter()
                        .find(|device| &device.0 == id)
                        .map_or("Saved device (unavailable)".into(), |d| d.1.clone()),
                },
            },
            VOLUME => format!("{}%", config.volume),
            REMEMBER => on_off(config.remember_volume),
            FORMAT => match config.stream_format {
                StreamFormat::Pcm16 => "PCM 16-bit",
                StreamFormat::Pcm24 => "PCM 24-bit",
                StreamFormat::Flac => "FLAC",
                StreamFormat::Opus => "Opus (lossy)",
            }
            .into(),
            TRACK => match config.track_action {
                TrackAction::Menu => "open the menu",
                TrackAction::Play => "play it",
                TrackAction::PlayFromHere => "play from here",
                TrackAction::PlayNext => "play next",
                TrackAction::AddToQueue => "add to queue",
            }
            .into(),
            MPRIS => on_off(config.mpris),
            NOTIFICATIONS => on_off(config.notifications),
            AUDIO_DETAILS => on_off(config.audio_details),
            ARRANGEMENT => match config.layout {
                Arrangement::Classic => "classic",
                Arrangement::Panes => "panes",
                Arrangement::Custom => "custom",
            }
            .into(),
            ART => match config.album_art {
                AlbumArt::Auto => "automatic",
                AlbumArt::Kitty => "kitty",
                AlbumArt::Sixel => "sixel",
                AlbumArt::Blocks => "blocks",
                AlbumArt::Off => "off",
            }
            .into(),
            SPECTRUM => match config.spectrum {
                Spectrum::Braille => "braille",
                Spectrum::Blocks => "blocks",
                Spectrum::Off => "off",
            }
            .into(),
            SOURCE => match config.source {
                Source::Column => "name",
                Source::Code => "short code",
                Source::Off => "off",
            }
            .into(),
            BRAILLE_SEEK_BAR => on_off(config.braille_seek_bar),
            PLAYER_BUTTONS => on_off(config.player_buttons),
            HINTS => on_off(config.key_hints),
            MOUSE => on_off(config.mouse),
            CONFIRM => on_off(config.confirm_quit),
            MODAL_POPUPS => on_off(config.modal_popups),
            CHECK_UPDATES => on_off(config.check_updates),
            LIBRARY..COLORS => {
                let entry = &LibraryEntry::ALL[field - LIBRARY];
                on_off(!config.library_hidden.contains(entry))
            }
            COLOR_BACKGROUND => self.colors.background.clone(),
            COLOR_FOREGROUND => self.colors.foreground.clone(),
            COLOR_ACCENT => self.colors.accent.clone(),
            COLOR_SECONDARY => self.colors.secondary.clone(),
            COLOR_SELECTION => self.colors.selection.clone(),
            _ => String::new(),
        }
    }

    /// What the selected field is for.
    fn help(&self) -> &'static str {
        match self.field {
            SERVER => "The direct address of Music Assistant, not a Home Assistant dashboard. HTTP sends the login without encryption; use HTTPS outside a trusted network.",
            USERNAME | PASSWORD if self.keeps_login() => "Only needed to log in again. Left empty, the current login is kept. The password is never saved.",
            USERNAME | PASSWORD => "A Music Assistant user. If you log in through Home Assistant, use a profile token instead. The password is never saved.",
            TOKEN if self.keeps_login() => "Left empty, the current token is kept. Type or paste one to replace it. Tokens are saved in the desktop keyring.",
            TOKEN => "Created in your Music Assistant profile; use it instead of a username and password. It is saved in the desktop keyring.",
            NAME => "What Music Assistant calls this computer.",
            SPEAKER => "Music Assistant can play on this computer while MA-TUI is open.",
            DEVICE => "Where this computer plays. The system default follows the desktop.",
            VOLUME if self.config.remember_volume => "Only used until there is a volume to remember. Turn that off to always start with this one.",
            VOLUME => "The volume this computer starts with. Changes made while playing are not kept.",
            REMEMBER => "Start with the volume this computer was last set to, instead of the startup volume.",
            FORMAT => "What to ask the server for first. PCM and FLAC sound the same; FLAC needs less network. 24-bit keeps all of a 24-bit track. A quality set for this player in Music Assistant comes first.",
            TRACK => "What Enter and a double-click do with a track. Playing replaces the queue; \"play from here\" also adds what follows in an album or playlist. P and a right-click always open the menu.",
            MPRIS => "Let the media keys and desktop bars control the player.",
            NOTIFICATIONS => "Show a desktop notification when the track changes. Needs media keys on.",
            AUDIO_DETAILS => "Show audio format and DSP path in the player (below the artist in classic, in the play bar border in panes).",
            ARRANGEMENT => "Classic uses bordered panes with the big player on top. Panes puts the library in a sidebar and a compact player at the bottom.",
            ART => "Automatic picks the best your terminal can draw. Blocks work in every terminal.",
            SPECTRUM => "The bars that move with the music. Braille is finer. Use blocks if your font has no braille characters.",
            SOURCE => "Show whether music comes from Spotify, Plex and so on: by name where there is room, as two letters, or off.",
            BRAILLE_SEEK_BAR => "Draw the seek bar with braille dots instead of a plain bar. Needs a font with braille glyphs.",
            PLAYER_BUTTONS => "Show transport buttons in the player bar. Clicking them needs Mouse on.",
            HINTS => "Name the keys at the bottom of the screen.",
            MOUSE => "Click and scroll in MA-TUI. Selecting text then needs Shift.",
            CONFIRM => "Ask when q is pressed. Ctrl-C always quits at once.",
            MODAL_POPUPS => "Show confirmations and text prompts as centered pop-up dialogs instead of inside the browser pane.",
            CHECK_UPDATES => "Check GitHub once a day for a newer MA-TUI release and show a notice when one is available.",
            LIBRARY..COLORS => "Whether the library lists this. Nothing is removed from Music Assistant.",
            COLOR_BACKGROUND => "Background override: #RRGGBB, default (transparent), or blank to inherit.",
            COLOR_FOREGROUND => "Main text override: #RRGGBB, default (terminal text), or blank to inherit.",
            COLOR_ACCENT => "Accent override for focus and highlights: #RRGGBB, default, or blank to inherit.",
            COLOR_SECONDARY => "Dim text and border override (light_foreground): #RRGGBB, default, or blank to inherit.",
            COLOR_SELECTION => "Selected row override: #RRGGBB, default (bold instead of fill), or blank to inherit.",
            _ if self.keeps_login() => "Save and return to the player.",
            _ => "Log in to the server, then save. Nothing is saved if the login fails.",
        }
    }

    fn draw_field(
        &self,
        frame: &mut Frame,
        palette: Palette,
        mouse: &Mouse,
        area: Rect,
        field: usize,
    ) {
        let selected = self.field == field;
        let dim = Style::default().fg(palette.secondary);
        let base = if selected {
            palette.selected()
        } else {
            Style::default()
        };
        let strong = if selected {
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        mouse.add(area, Spot::Setting(field));
        let value = self.value(field);
        // One column on the left, then two for the arrows or the cursor.
        let width = (area.width as usize).saturating_sub(LABEL + 5);
        let mut line = vec![Span::styled(
            format!(" {:<w$}", LABELS[field], w = LABEL - 1),
            if selected { strong } else { dim },
        )];
        if field <= NAME {
            line.push(Span::raw("  "));
            let value = if selected {
                tail(&value, width)
            } else {
                crate::ui::fit_columns(&value, width)
            };
            let empty = value.is_empty();
            line.push(Span::raw(value));
            if selected {
                line.push(Span::styled("▏", strong));
            }
            if empty && (USERNAME..=TOKEN).contains(&field) && self.keeps_login() {
                let kept = if field == TOKEN {
                    "keep current token"
                } else {
                    "not needed"
                };
                line.push(Span::styled(kept, dim.add_modifier(Modifier::ITALIC)));
            }
        } else {
            let value = crate::ui::fit_columns(&value, width);
            let arrow = if selected { strong } else { dim };
            let start = area.x + LABEL as u16;
            let end = 4 + crate::ui::columns(&value) as u16;
            let spot = |x: u16, width: u16| Rect { x, width, ..area }.intersection(area);
            mouse.add(spot(start, end), Spot::Step(field, true));
            mouse.add(spot(start, 2), Spot::Step(field, false));
            line.push(Span::styled("‹ ", arrow));
            line.push(Span::styled(value, strong));
            line.push(Span::styled(" ›", arrow));
        }
        frame.render_widget(Paragraph::new(Line::from(line)).style(base), area);
    }

    /// Editable custom color field with a live swatch.
    fn draw_color_field(
        &self,
        frame: &mut Frame,
        palette: Palette,
        mouse: &Mouse,
        area: Rect,
        field: usize,
    ) {
        let selected = self.field == field;
        let dim = Style::default().fg(palette.secondary);
        let base = if selected {
            palette.selected()
        } else {
            Style::default()
        };
        let strong = if selected {
            Style::default()
                .fg(palette.accent)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        mouse.add(area, Spot::Setting(field));
        let raw = self.value(field);
        let swatch = match crate::theme::preview(&raw) {
            Some(Color::Reset) => Span::styled("░░ ", dim),
            Some(color) => Span::styled("██ ", Style::default().fg(color)),
            None if raw.trim().is_empty() => Span::raw("   "),
            None => Span::styled("?? ", Style::default().fg(palette.accent)),
        };
        let width = (area.width as usize).saturating_sub(17);
        let mut line = vec![
            Span::styled(
                format!(" {:<11} ", LABELS[field]),
                if selected { strong } else { dim },
            ),
            swatch,
        ];
        let shown = if selected {
            tail(&raw, width)
        } else {
            crate::ui::fit_columns(&raw, width)
        };
        if shown.is_empty() && !selected {
            line.push(Span::styled("inherit", dim.add_modifier(Modifier::ITALIC)));
        } else {
            line.push(Span::raw(shown));
            if selected {
                line.push(Span::styled("▏", strong));
            }
        }
        frame.render_widget(Paragraph::new(Line::from(line)).style(base), area);
    }

    /// The library's entries are many and short, so they get a mark instead of
    /// a value and more than one column.
    fn draw_entries(&self, frame: &mut Frame, palette: Palette, mouse: &Mouse, area: Rect) {
        let columns = library_columns(area.width + 2);
        let rows = LibraryEntry::ALL.len().div_ceil(columns);
        let parts = Layout::horizontal(vec![Constraint::Fill(1); columns]).split(area);
        for (index, field) in (LIBRARY..COLORS).enumerate() {
            let column = parts[index / rows];
            let cell = Rect {
                y: column.y + (index % rows) as u16,
                height: 1,
                ..column
            }
            .intersection(area);
            let shown = self.value(field) == "on";
            let style = if self.field == field {
                palette
                    .selected()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD)
            } else if shown {
                Style::default()
            } else {
                Style::default().fg(palette.secondary)
            };
            mouse.add(cell, Spot::Step(field, true));
            let mark = if shown { "x" } else { " " };
            frame.render_widget(
                Paragraph::new(format!(" [{mark}] {}", LABELS[field])).style(style),
                cell,
            );
        }
    }

    fn draw_box(
        &self,
        frame: &mut Frame,
        palette: Palette,
        mouse: &Mouse,
        area: Rect,
        index: usize,
    ) {
        let (title, fields) = BOXES[index].clone();
        let focused = fields.contains(&self.field);
        let inner = crate::panes::pane(frame, area, palette, title, focused);
        if fields.start == LIBRARY {
            return self.draw_entries(frame, palette, mouse, inner);
        }
        if fields.start == COLORS {
            for (row, field) in inner.rows().zip(fields) {
                self.draw_color_field(frame, palette, mouse, row, field);
            }
            return;
        }
        let visible = inner.height as usize;
        let offset = if focused && visible > 0 {
            let pos = self.field.saturating_sub(fields.start);
            pos.saturating_add(1).saturating_sub(visible)
        } else {
            0
        };
        for (row, field) in inner.rows().zip(fields.skip(offset)) {
            self.draw_field(frame, palette, mouse, row, field);
        }
    }

    pub fn draw(&self, frame: &mut Frame, palette: Palette, mouse: &Mouse) {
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
                Paragraph::new("MA-TUI settings\nResize to 50 x 16\nEsc: cancel"),
                area,
            );
            return;
        }
        let box_height = |index: usize, width: u16| {
            let fields = &BOXES[index].1;
            let columns = if fields.start == LIBRARY {
                library_columns(width)
            } else {
                1
            };
            fields.len().div_ceil(columns) as u16 + 2
        };
        let library = BOXES.len() - 2;
        let colors = BOXES.len() - 1;
        let in_library = BOXES[library].1.contains(&self.field);
        let in_colors = BOXES[colors].1.contains(&self.field);
        // What there is to say about those is short.
        let room = area.height - if in_library { 5 } else { 6 };
        // Side by side if there is room, and otherwise as many boxes below one
        // another as fit, the selected field's among them.
        let wide = area.width >= 100;
        let side_by_side_bottom = area.width >= 110;
        let color_box_width: u16 = 38;
        let pairs = (box_height(0, area.width / 2) + box_height(1, area.width / 2))
            .max(box_height(2, area.width / 2) + box_height(3, area.width / 2));
        let bottom_height = if side_by_side_bottom {
            box_height(library, area.width - color_box_width)
                .max(box_height(colors, color_box_width))
        } else {
            box_height(library, area.width) + box_height(colors, area.width)
        };
        // The library and colors go below the pairs, or take their place when needed.
        let all_six = wide && pairs + bottom_height <= room;
        let paired = wide && room >= 14 && (all_six || (!in_library && !in_colors));
        let total: u16 = match (all_six, paired) {
            (true, _) => pairs + bottom_height,
            (_, true) => pairs,
            _ => (0..BOXES.len())
                .map(|index| box_height(index, area.width))
                .sum(),
        };
        let [title, boxes, buttons, text, keys] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(total.min(room)),
            Constraint::Length(1),
            Constraint::Min(if in_library { 2 } else { 3 }),
            Constraint::Length(1),
        ])
        .areas(area);
        let strong = Style::default()
            .fg(palette.accent)
            .add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(palette.secondary);
        let tab_style = |active: bool| {
            if active {
                palette.filled()
            } else {
                dim
            }
        };
        let general_active = self.tab == SettingsTab::General;
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" SETTINGS  ", strong),
                Span::styled(" General ", tab_style(general_active)),
                Span::raw(" "),
                Span::styled(" Shortcuts ", tab_style(!general_active)),
                Span::styled("  Ctrl-←/→", dim),
            ])),
            title,
        );
        mouse.add(
            Rect {
                x: title.x + 11,
                y: title.y,
                width: 9,
                height: 1,
            },
            Spot::Setting(TAB_GENERAL),
        );
        mouse.add(
            Rect {
                x: title.x + 21,
                y: title.y,
                width: 11,
                height: 1,
            },
            Spot::Setting(TAB_SHORTCUTS),
        );

        if self.tab == SettingsTab::Shortcuts {
            self.draw_shortcuts(frame, palette, mouse, boxes, buttons, text, keys);
            return;
        }

        let columns: Vec<(Rect, Vec<usize>)> = if paired {
            let top = Rect {
                height: pairs.min(boxes.height),
                ..boxes
            };
            let [left, right] =
                Layout::horizontal([Constraint::Ratio(1, 2), Constraint::Ratio(1, 2)]).areas(top);
            let mut columns = vec![(left, vec![0, 1]), (right, vec![2, 3])];
            if all_six {
                let below = Rect {
                    y: boxes.y + pairs,
                    height: boxes.height.saturating_sub(pairs),
                    ..boxes
                };
                if side_by_side_bottom {
                    let [lib_col, color_col] = Layout::horizontal([
                        Constraint::Min(area.width - color_box_width),
                        Constraint::Length(color_box_width),
                    ])
                    .areas(below);
                    columns.push((lib_col, vec![library]));
                    columns.push((color_col, vec![colors]));
                } else {
                    columns.push((below, vec![library, colors]));
                }
            }
            columns
        } else {
            let current = BOXES
                .iter()
                .position(|(_, fields)| fields.contains(&self.field))
                .unwrap_or(BOXES.len() - 1);
            let mut first = current;
            let mut used = box_height(current, boxes.width);
            while first > 0 && used + box_height(first - 1, boxes.width) <= boxes.height {
                first -= 1;
                used += box_height(first, boxes.width);
            }
            vec![(boxes, (first..BOXES.len()).collect())]
        };
        for (column, shown) in columns {
            let mut y = column.y;
            for index in shown {
                let remaining = column.bottom().saturating_sub(y);
                let h = box_height(index, column.width);
                let h = if h <= remaining {
                    h
                } else if (y == column.y && remaining >= 3) || (paired && remaining >= 6) {
                    remaining
                } else {
                    break;
                };
                let area = Rect {
                    y,
                    height: h,
                    ..column
                };
                self.draw_box(frame, palette, mouse, area, index);
                y = area.bottom();
            }
        }

        let mut x = buttons.x + 1;
        let save = if self.keeps_login() {
            "[ Save ]"
        } else {
            "[ Test connection and save ]"
        };
        for (label, spot, style) in [
            (
                save,
                Spot::Setting(SAVE),
                if self.field == SAVE {
                    strong.patch(palette.selected())
                } else {
                    Style::default()
                },
            ),
            ("[ Cancel ]", Spot::Key(KeyCode::Esc), Style::default()),
        ] {
            let button = Rect {
                x,
                width: label.len() as u16,
                ..buttons
            };
            mouse.add(button, spot);
            frame.render_widget(Paragraph::new(label).style(style), button);
            x = button.right() + 2;
        }

        // What just happened comes before what the field is for.
        let mut lines = Vec::new();
        if !self.message.is_empty() {
            lines.push(Line::styled(self.message.clone(), strong));
        }
        lines.push(Line::styled(self.help(), dim));
        frame.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }),
            Rect {
                x: text.x + 1,
                width: text.width - 2,
                ..text
            },
        );
        let hint = match self.field {
            SERVER..=NAME | COLORS..SAVE => {
                "↑/↓ move · Tab next panel · Ctrl-U clear · Ctrl-S save · Esc cancel"
            }
            LIBRARY..COLORS => {
                "↑/↓ move · Space show or hide · Tab next panel · Ctrl-S save · Esc cancel"
            }
            SAVE => "Enter save · Tab next panel · Esc cancel",
            _ => "↑/↓ move · ←/→ change · Tab next panel · Ctrl-S save · Esc cancel",
        };
        frame.render_widget(Paragraph::new(format!(" {hint}")).style(dim), keys);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_shortcuts(
        &self,
        frame: &mut Frame,
        palette: Palette,
        mouse: &Mouse,
        boxes: Rect,
        buttons: Rect,
        text: Rect,
        keys_bar: Rect,
    ) {
        let strong = Style::default()
            .fg(palette.accent)
            .add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(palette.secondary);
        let block = Block::bordered()
            .title(Span::styled(" Shortcuts ", strong))
            .border_style(Style::default().fg(palette.accent));
        let inner = block.inner(boxes);
        frame.render_widget(block, boxes);

        enum Row {
            Section(&'static str),
            Entry(usize, crate::keys::Shortcut),
        }
        let mut rows = Vec::new();
        let mut section = "";
        let mut selected_row = 0usize;
        for (index, shortcut) in crate::keys::Shortcut::all().enumerate() {
            if shortcut.section() != section {
                section = shortcut.section();
                rows.push(Row::Section(section));
            }
            if index == self.shortcut {
                selected_row = rows.len();
            }
            rows.push(Row::Entry(index, shortcut));
        }
        let height = inner.height as usize;
        let offset = if height == 0 || selected_row < height {
            0
        } else {
            selected_row + 1 - height
        };
        for (area, row) in inner.rows().zip(rows.iter().skip(offset)) {
            match row {
                Row::Section(name) => {
                    frame.render_widget(
                        Paragraph::new(Line::styled(
                            format!(" {name}"),
                            dim.add_modifier(Modifier::BOLD),
                        )),
                        area,
                    );
                }
                Row::Entry(index, shortcut) => {
                    let selected = *index == self.shortcut;
                    let changed = self.config.keys.is_changed(*shortcut);
                    let marker = if changed { "*" } else { " " };
                    let bound = if selected && self.capturing.is_some() {
                        "[ press a key… ]".to_owned()
                    } else {
                        self.config.keys.names(*shortcut)
                    };
                    let width = area.width as usize;
                    let key_col = width.saturating_sub(20).clamp(20, 42);
                    let label_width = key_col.saturating_sub(3);
                    let label = crate::ui::fit_columns(shortcut.label(), label_width);
                    let pad = label_width.saturating_sub(crate::ui::columns(&label));
                    let line = Line::from(vec![
                        Span::styled(
                            format!(" {marker} {label}{}", " ".repeat(pad)),
                            if selected { strong } else { Style::default() },
                        ),
                        Span::raw(" "),
                        Span::styled(
                            crate::ui::fit_columns(&bound, width.saturating_sub(key_col + 1)),
                            if selected || changed { strong } else { dim },
                        ),
                    ]);
                    let style = if selected {
                        palette.selected()
                    } else {
                        Style::default()
                    };
                    frame.render_widget(Paragraph::new(line).style(style), area);
                }
            }
        }

        let mut x = buttons.x + 1;
        let save = if self.keeps_login() {
            "[ Save ]"
        } else {
            "[ Test connection and save ]"
        };
        for (label, spot) in [
            (save, Spot::Setting(SAVE)),
            ("[ Cancel ]", Spot::Key(KeyCode::Esc)),
        ] {
            let button = Rect {
                x,
                width: label.len() as u16,
                ..buttons
            };
            mouse.add(button, spot);
            frame.render_widget(Paragraph::new(label), button);
            x = button.right() + 2;
        }

        let mut lines = Vec::new();
        if !self.message.is_empty() {
            lines.push(Line::styled(self.message.clone(), strong));
        }
        lines.push(Line::styled(
            "Enter replaces the key; a adds another; Delete removes; r resets one; R resets all. Changes apply on save.",
            dim,
        ));
        frame.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }),
            Rect {
                x: text.x + 1,
                width: text.width.saturating_sub(2),
                ..text
            },
        );
        frame.render_widget(
            Paragraph::new(
                " ↑/↓ move · Enter rebind · a add · Del remove · r reset · R reset all · Ctrl-←/→ tabs · Ctrl-S save",
            )
            .style(dim),
            keys_bar,
        );
    }
}

/// List the audio outputs in a process of its own. Probing them makes ALSA
/// write to the terminal, which would land in the middle of the screen.
async fn list_devices() -> Vec<(String, String)> {
    let listing = tokio::process::Command::new("/proc/self/exe")
        .arg("--list-devices")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let Ok(Ok(output)) = tokio::time::timeout(std::time::Duration::from_secs(10), listing).await
    else {
        return Vec::new();
    };
    parse_devices(&String::from_utf8_lossy(&output.stdout))
}

/// Read what `--list-devices` prints: an id, then its name indented by two.
fn parse_devices(listing: &str) -> Vec<(String, String)> {
    let mut devices = Vec::new();
    let mut id = None;
    for line in listing.lines() {
        match (line.strip_prefix("  "), id.take()) {
            (Some(name), Some(id)) => devices.push((id, name.to_owned())),
            (Some(_), None) => {}
            (None, _) => id = Some(line.to_owned()),
        }
    }
    devices
}

enum Update {
    Devices(Vec<(String, String)>),
    Saved(Box<Result<(Config, String), String>>),
}

/// Shows the settings in an `App` and saves them, without waiting in the
/// interface. Nothing about the application changes until they are saved.
pub struct Editor {
    config: Config,
    token: Option<String>,
    path: std::path::PathBuf,
    theme_paths: Vec<std::path::PathBuf>,
    updates: std::sync::mpsc::Receiver<Update>,
    sender: std::sync::mpsc::Sender<Update>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Editor {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Editor {
    pub fn new(config: Config, token: Option<String>, path: &Path) -> Self {
        let (sender, updates) = std::sync::mpsc::channel();
        Self {
            config,
            token,
            path: path.to_owned(),
            theme_paths: crate::theme::paths(),
            updates,
            sender,
            tasks: Vec::new(),
        }
    }

    /// Override the palette search paths (used by tests to stay isolated).
    pub fn with_theme_paths(mut self, paths: Vec<std::path::PathBuf>) -> Self {
        self.theme_paths = paths;
        self
    }

    /// The configuration as last saved.
    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn set_layout(&mut self, layout: Arrangement, custom: Option<crate::layout::LayoutNode>) {
        self.config.layout = layout;
        self.config.custom_layout = custom;
    }

    fn stop(&mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
        }
    }

    pub fn open(&mut self, app: &mut App) {
        let mut settings = Settings::new(self.config.clone());
        settings.saved = self.token.is_some().then(|| self.config.server.clone());
        if let Some(path) = self.theme_paths.first() {
            settings.colors = CustomColors::load(path);
        }
        app.settings = Some(settings);
        let sender = self.sender.clone();
        self.tasks.push(tokio::spawn(async move {
            let _ = sender.send(Update::Devices(list_devices().await));
        }));
    }

    pub fn close(&mut self, app: &mut App) {
        self.stop();
        app.settings = None;
        // Something may have been on its way already.
        while self.updates.try_recv().is_ok() {}
    }

    pub fn save(&mut self, app: &mut App) {
        let Some(settings) = app.settings.as_mut().filter(|settings| !settings.busy) else {
            return;
        };
        if let Err(message) = settings.colors.validate() {
            settings.message = message.into();
            return;
        }
        let config = settings.config.clone();
        let colors = settings.colors.clone();
        let theme_path = self.theme_paths.first().cloned();
        // Keep the form intact while testing. A failed request must remain
        // retryable without re-entering a long token; rendering stays masked.
        let username = settings.username.clone();
        let password = settings.password.clone();
        let entered = settings.token.clone();
        let saved = (config.server == self.config.server)
            .then(|| self.token.clone())
            .flatten();
        let keep = settings.keeps_login();
        let path = self.path.clone();
        let sender = self.sender.clone();
        settings.busy = true;
        settings.message = if keep {
            "Saving…"
        } else {
            "Testing login and saving to the desktop keyring…"
        }
        .into();
        self.tasks.push(tokio::spawn(async move {
            let save_colors = || -> Result<()> {
                if let Some(theme_path) = &theme_path {
                    colors.save(theme_path)?;
                } else if !colors.is_empty() {
                    anyhow::bail!("Could not locate config directory for colors.toml");
                }
                Ok(())
            };
            let result = async {
                let config = Config::parse(&toml::to_string(&config)?)?;
                // Not depending on the server here lets everything else be
                // changed while it is away.
                if let Some(token) = saved.clone().filter(|_| keep) {
                    config.save(&path)?;
                    save_colors()?;
                    return Ok((config, token));
                }
                let token = if !entered.is_empty() {
                    entered
                } else if !username.is_empty() || !password.is_empty() {
                    ApiClient::login(&config.server, &username, &password).await?
                } else if let Some(token) = saved {
                    token
                } else {
                    crate::credentials::load(&config.server, &config.player_id).await?
                };
                let api = ApiClient::new(&config.server, &token)?;
                api.verify().await?;
                crate::credentials::save(&config.server, &config.player_id, &token).await?;
                config.save(&path)?;
                save_colors()?;
                Ok::<_, anyhow::Error>((config, token))
            }
            .await;
            let _ = sender.send(Update::Saved(Box::new(result.map_err(|e| e.to_string()))));
        }));
    }

    /// Take in what the tasks have found. The first value says whether the
    /// screen changed; the second is the new configuration once it is saved,
    /// when the settings are closed as well.
    pub fn poll(&mut self, app: &mut App) -> (bool, Option<(Config, String)>) {
        let mut changed = false;
        while let Ok(update) = self.updates.try_recv() {
            let Some(settings) = app.settings.as_mut() else {
                continue;
            };
            changed = true;
            match update {
                Update::Devices(devices) => settings.devices = Some(devices),
                Update::Saved(saved) => match *saved {
                    Err(message) => {
                        settings.busy = false;
                        settings.message = message;
                    }
                    Ok((config, token)) => {
                        self.close(app);
                        self.config = config.clone();
                        self.token = Some(token.clone());
                        app.palette = Palette::default();
                        crate::theme::reload(&mut app.palette, &self.theme_paths);
                        return (true, Some((config, token)));
                    }
                },
            }
        }
        (changed, None)
    }
}

/// Whether two configurations describe the same local speaker, so that one
/// already playing can stay. The volume is only what it starts with.
pub fn same_speaker(a: &Config, b: &Config) -> bool {
    let speaker = |config: &Config| {
        (
            config.server.clone(),
            config.player_id.clone(),
            config.player_name.clone(),
            config.device_id.clone(),
            config.output_buffer_frames,
            config.local_playback,
            config.stream_format,
        )
    };
    speaker(a) == speaker(b)
}

/// Whether going from one to the other needs no new connection, only `show`.
pub fn only_display(a: &Config, b: &Config) -> bool {
    same_speaker(a, b)
        && (a.album_art, a.mpris, a.notifications) == (b.album_art, b.mpris, b.notifications)
}

/// Apply the settings that concern only the screen.
pub fn show(app: &mut App, config: &Config) {
    app.spectrum_style = config.spectrum;
    app.audio_details = config.audio_details;
    app.braille_seek_bar = config.braille_seek_bar;
    app.player_buttons = config.player_buttons;
    app.key_hints = config.key_hints;
    app.confirm_quit = config.confirm_quit;
    app.modal_popups = config.modal_popups;
    if !config.check_updates {
        app.update_available = None;
    }
    app.keys = config.keys.clone();
    if app.layout != config.layout {
        app.narrowing = false;
    }
    app.layout = config.layout;
    app.custom_layout = config.custom_layout.clone();
    app.source = config.source;
    app.track_action = config.track_action;
    app.music.hide(&config.library_hidden);
    if app.layout == Arrangement::Classic && app.focus == crate::ui::Focus::Library {
        app.focus = crate::ui::Focus::Music;
    }
    app.mouse.enabled = config.mouse;
}

/// The settings on their own, for when there is nothing to connect to yet.
pub fn run(
    config: Config,
    existing: Option<String>,
    path: &Path,
) -> Result<Option<(Config, String)>> {
    let mut app = App {
        mouse: Mouse::new(config.mouse),
        ..App::default()
    };
    let mut editor = Editor::new(config, existing, path);
    editor.open(&mut app);
    let editor = std::cell::RefCell::new(editor);
    let mut completed = None;
    crate::terminal_ui::run(
        app,
        |app| {
            let (changed, saved) = editor.borrow_mut().poll(app);
            if saved.is_some() {
                completed = saved;
                app.exit = true;
            }
            changed
        },
        |app, action| match action {
            Action::SaveSettings => editor.borrow_mut().save(app),
            Action::CloseSettings => app.exit = true,
            _ => {}
        },
    )?;
    Ok(completed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_printed_devices_are_read_back() {
        let listing = "alsa:default\n  Default, Sound Server\nalsa:hw:CARD=0\n  \n";
        assert_eq!(
            parse_devices(listing),
            [
                ("alsa:default".into(), "Default, Sound Server".into()),
                ("alsa:hw:CARD=0".into(), String::new()),
            ]
        );
        assert!(parse_devices("  a name alone\n").is_empty());
    }

    #[test]
    fn only_what_the_speaker_uses_restarts_it() {
        let old = Config::default();
        let change = |edit: fn(&mut Config)| {
            let mut new = old.clone();
            edit(&mut new);
            (same_speaker(&old, &new), only_display(&old, &new))
        };
        assert_eq!(change(|c| c.layout = Arrangement::Panes), (true, true));
        assert_eq!(change(|c| c.layout = Arrangement::Custom), (true, true));
        assert_eq!(change(|c| c.volume = 100), (true, true));
        assert_eq!(change(|c| c.remember_volume = true), (true, true));
        assert_eq!(change(|c| c.confirm_quit = true), (true, true));
        assert_eq!(change(|c| c.modal_popups = false), (true, true));
        assert_eq!(change(|c| c.check_updates = false), (true, true));
        assert_eq!(
            change(|c| {
                c.keys
                    .set(
                        crate::keys::Shortcut::Quit,
                        vec!["Alt-q".to_owned().try_into().unwrap()],
                    )
                    .unwrap();
            }),
            (true, true)
        );
        assert_eq!(
            change(|c| c.library_hidden = vec![LibraryEntry::Audiobooks]),
            (true, true)
        );
        assert_eq!(change(|c| c.track_action = TrackAction::Play), (true, true));
        assert_eq!(change(|c| c.spectrum = Spectrum::Off), (true, true));
        assert_eq!(change(|c| c.source = Source::Off), (true, true));
        assert_eq!(change(|c| c.audio_details = false), (true, true));
        assert_eq!(change(|c| c.braille_seek_bar = true), (true, true));
        assert_eq!(change(|c| c.player_buttons = true), (true, true));
        assert_eq!(change(|c| c.album_art = AlbumArt::Off), (true, false));
        assert_eq!(change(|c| c.notifications = true), (true, false));
        assert_eq!(change(|c| c.player_name = "Desk".into()), (false, false));
        assert_eq!(change(|c| c.device_id = Some("x".into())), (false, false));
        assert_eq!(
            change(|c| c.stream_format = StreamFormat::Flac),
            (false, false)
        );
        assert_eq!(change(|c| c.server.push('x')), (false, false));
    }

    #[test]
    fn show_resets_library_focus_when_switching_to_classic() {
        let mut app = App {
            layout: Arrangement::Panes,
            focus: crate::ui::Focus::Library,
            ..App::default()
        };
        let config = Config {
            layout: Arrangement::Classic,
            ..Config::default()
        };
        show(&mut app, &config);
        assert_eq!(app.layout, Arrangement::Classic);
        assert!(app.focus == crate::ui::Focus::Music);
    }
}
