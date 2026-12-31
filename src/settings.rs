use crate::{
    api::ApiClient,
    config::{AlbumArt, Config, Layout as Arrangement, Spectrum},
    mouse::{Mouse, Spot},
    theme::Palette,
    ui::{Action, App},
};
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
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
pub const MPRIS: usize = 8;
pub const NOTIFICATIONS: usize = 9;
pub const ARRANGEMENT: usize = 10;
pub const ART: usize = 11;
pub const SPECTRUM: usize = 12;
pub const HINTS: usize = 13;
pub const MOUSE: usize = 14;
pub const SAVE: usize = 15;
const FIELDS: usize = 16;

/// Each box and the fields in it.
const BOXES: [(&str, std::ops::Range<usize>); 4] = [
    ("Connection", SERVER..NAME),
    ("This computer as a speaker", NAME..MPRIS),
    ("Playback", MPRIS..ARRANGEMENT),
    ("Appearance", ARRANGEMENT..SAVE),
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
    "Media keys",
    "Notifications",
    "Layout",
    "Album art",
    "Spectrum",
    "Key hints",
    "Mouse",
];
/// The column the values start in.
const LABEL: usize = 20;

pub struct Settings {
    pub config: Config,
    pub username: String,
    pub password: String,
    pub token: String,
    pub field: usize,
    pub busy: bool,
    pub message: String,
    pub devices: Vec<(String, String)>,
    /// The server there is a login for, which blank credentials keep.
    pub saved: Option<String>,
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
            field: SERVER,
            busy: false,
            message: String::new(),
            devices: crate::audio::devices()
                .unwrap_or_default()
                .into_iter()
                .map(|d| (d.id, d.name))
                .collect(),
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
                let mut all = vec![None];
                all.extend(self.devices.iter().map(|device| Some(&device.0)));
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
            MPRIS => config.mpris = !config.mpris,
            NOTIFICATIONS => config.notifications = !config.notifications,
            ARRANGEMENT => cycle(
                &mut config.layout,
                &[Arrangement::Classic, Arrangement::Panes],
                forward,
            ),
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
                &[Spectrum::Braille, Spectrum::Blocks],
                forward,
            ),
            HINTS => config.key_hints = !config.key_hints,
            MOUSE => config.mouse = !config.mouse,
            _ => return false,
        }
        true
    }

    pub fn key(&mut self, key: KeyEvent) -> Action {
        if key.code == KeyCode::Esc {
            return Action::Quit;
        }
        if self.busy {
            return Action::None;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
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
            return Some(Action::Quit);
        }
        if self.busy {
            return None;
        }
        match spot {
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
                Some(id) => self
                    .devices
                    .iter()
                    .find(|device| &device.0 == id)
                    .map_or("Saved device (unavailable)".into(), |d| d.1.clone()),
            },
            VOLUME => format!("{}%", config.volume),
            MPRIS => on_off(config.mpris),
            NOTIFICATIONS => on_off(config.notifications),
            ARRANGEMENT => match config.layout {
                Arrangement::Classic => "classic",
                Arrangement::Panes => "panes",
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
            }
            .into(),
            HINTS => on_off(config.key_hints),
            MOUSE => on_off(config.mouse),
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
            VOLUME => "The volume this computer starts with. Changes made while playing are not kept.",
            MPRIS => "Let the media keys and desktop bars control the player.",
            NOTIFICATIONS => "Show a desktop notification when the track changes. Needs media keys on.",
            ARRANGEMENT => "Classic has the player on top. Panes has a library sidebar and the player at the bottom.",
            ART => "Automatic picks the best your terminal can draw. Blocks work in every terminal.",
            SPECTRUM => "Braille is finer. Use blocks if your font has no braille characters.",
            HINTS => "Name the keys at the bottom of the screen.",
            MOUSE => "Click and scroll in MA-TUI. Selecting text then needs Shift.",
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
            Style::default().bg(palette.selection)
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
        for (row, field) in inner.rows().zip(fields) {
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
        let height = |index: usize| BOXES[index].1.len() as u16 + 2;
        // Side by side if there is room, and otherwise as many boxes below one
        // another as fit, the selected field's among them.
        let wide = area.width >= 100;
        let total = if wide {
            (height(0) + height(1)).max(height(2) + height(3))
        } else {
            (0..BOXES.len()).map(height).sum()
        };
        let [title, boxes, buttons, text, keys] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(total.min(area.height - 6)),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .areas(area);
        let strong = Style::default()
            .fg(palette.accent)
            .add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(palette.secondary);
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" SETTINGS", strong),
                Span::styled(concat!("  MA-TUI v", env!("CARGO_PKG_VERSION")), dim),
            ])),
            title,
        );

        let columns: Vec<(Rect, Vec<usize>)> = if wide && total <= boxes.height {
            let [left, right] =
                Layout::horizontal([Constraint::Ratio(1, 2), Constraint::Ratio(1, 2)]).areas(boxes);
            vec![(left, vec![0, 1]), (right, vec![2, 3])]
        } else {
            let current = BOXES
                .iter()
                .position(|(_, fields)| fields.contains(&self.field))
                .unwrap_or(BOXES.len() - 1);
            let mut first = current;
            let mut used = height(current);
            while first > 0 && used + height(first - 1) <= boxes.height {
                first -= 1;
                used += height(first);
            }
            vec![(boxes, (first..BOXES.len()).collect())]
        };
        for (column, shown) in columns {
            let mut y = column.y;
            for index in shown {
                if y + height(index) > column.bottom() {
                    break;
                }
                let area = Rect {
                    y,
                    height: height(index),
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
                    strong.bg(palette.selection)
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
            SERVER..=NAME => "↑/↓ move · Tab next panel · Ctrl-U clear · Ctrl-S save · Esc cancel",
            SAVE => "Enter save · Tab next panel · Esc cancel",
            _ => "↑/↓ move · ←/→ change · Tab next panel · Ctrl-S save · Esc cancel",
        };
        frame.render_widget(Paragraph::new(format!(" {hint}")).style(dim), keys);
    }
}

/// A separate screen keeps editing credentials isolated from playback shortcuts.
pub fn run(
    config: Config,
    existing: Option<String>,
    path: &Path,
) -> Result<Option<(Config, String)>> {
    let previous_server = config.server.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let mouse = Mouse::new(config.mouse);
    let mut settings = Settings::new(config);
    settings.saved = existing.is_some().then(|| previous_server.clone());
    let mut completed = None;
    let mut task: Option<tokio::task::JoinHandle<()>> = None;
    let result = crate::terminal_ui::run(
        App {
            settings: Some(settings),
            mouse,
            ..App::default()
        },
        |app| {
            let Ok(result) = rx.try_recv() else {
                return false;
            };
            match result {
                Ok(connection) => {
                    completed = Some(connection);
                    app.exit = true;
                }
                Err(message) => {
                    let s = app.settings.as_mut().unwrap();
                    s.busy = false;
                    s.message = message;
                }
            }
            true
        },
        |app, action| {
            if action != Action::SaveSettings {
                return;
            }
            let settings = app.settings.as_mut().unwrap();
            let config = settings.config.clone();
            // Keep the form intact while testing. A failed request must remain
            // retryable without re-entering a long token; rendering stays masked.
            let username = settings.username.clone();
            let password = settings.password.clone();
            let entered = settings.token.clone();
            let saved = if config.server == previous_server {
                existing.clone()
            } else {
                None
            };
            let keep = settings.keeps_login();
            let path = path.to_owned();
            let tx = tx.clone();
            settings.busy = true;
            settings.message = if keep {
                "Saving…"
            } else {
                "Testing login and saving to the desktop keyring…"
            }
            .into();
            task = Some(tokio::spawn(async move {
                let result = async {
                    let config = Config::parse(&toml::to_string(&config)?)?;
                    // Not depending on the server here lets everything else be
                    // changed while it is away.
                    if let Some(token) = saved.clone().filter(|_| keep) {
                        config.save(&path)?;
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
                    Ok::<_, anyhow::Error>((config, token))
                }
                .await;
                let _ = tx.send(result.map_err(|e| e.to_string()));
            }));
        },
    );
    if let Some(task) = task {
        task.abort();
    }
    result?;
    Ok(completed)
}
