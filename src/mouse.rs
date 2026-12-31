//! Mouse input. Drawing records where things ended up, and a click or a turn
//! of the wheel becomes the cursor move or key press it stands for, so the
//! mouse can do nothing the keyboard could not.
use crate::ui::{Action, App, Focus};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// Rows one turn of the wheel moves.
const WHEEL: isize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Library,
    Players,
    Music,
    Queue,
    Search,
    Menu,
    Details,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Somewhere in a pane, beside its rows.
    Pane(Pane),
    /// An entry of a pane, by its index in the whole list.
    Row(Pane, usize),
    /// Leave the open page, menu or details for what was there before.
    Back,
    /// Return from the search results or the queue to the browser.
    Browser,
    /// Show the queue, or what it covers when it is already there.
    Queue,
    /// The label of a pane that starts its filter, or clears the one it has.
    Filter(Pane),
    /// A label that stands for a key.
    Key(KeyCode),
    Progress,
    /// The rest of the player.
    Player,
    /// A field of the settings.
    Setting(usize),
    /// A choice in the settings: on to the next value, or back.
    Step(usize, bool),
}

/// What the last frame put where. Drawing only borrows the state it draws, so
/// this is filled through a shared reference.
pub struct Mouse {
    pub enabled: bool,
    spots: RefCell<Vec<(Rect, Spot)>>,
    /// The first row shown of each pane. A list that forgot it would jump
    /// under the pointer when a click moves its cursor.
    offsets: [Cell<usize>; 7],
    /// The same for each panel of the search results.
    pub(crate) panels: [Cell<usize>; 7],
    /// The row clicked last, and when. A second click soon enough plays it.
    pub clicked: Option<(Pane, usize, Instant)>,
}

/// How far apart the clicks of a double-click may be.
const DOUBLE: Duration = Duration::from_millis(400);

impl Default for Mouse {
    fn default() -> Self {
        Self::new(false)
    }
}

impl Mouse {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            spots: RefCell::default(),
            offsets: Default::default(),
            panels: Default::default(),
            clicked: None,
        }
    }

    pub fn clear(&self) {
        self.spots.borrow_mut().clear();
    }

    /// Record a spot. One recorded later is on top.
    pub fn add(&self, area: Rect, spot: Spot) {
        self.spots.borrow_mut().push((area, spot));
    }

    /// The first row to show, never past what fills `visible` rows.
    pub fn offset(&self, pane: Pane, len: usize, visible: usize) -> usize {
        self.offsets[pane as usize]
            .get()
            .min(len.saturating_sub(visible))
    }

    /// Record a list of `len` entries, each `height` rows tall, as drawn.
    pub fn list(&self, pane: Pane, area: Rect, offset: usize, height: u16, len: usize) {
        self.offsets[pane as usize].set(offset);
        let shown = area.height.div_ceil(height.max(1));
        for (row, index) in (0..shown).zip(offset..len) {
            let line = Rect {
                y: area.y + row * height,
                height,
                ..area
            };
            self.add(line.intersection(area), Spot::Row(pane, index));
        }
    }

    /// Record one-row entries that are not all of their list: `among` holds
    /// the index of each in it.
    pub fn some(&self, pane: Pane, area: Rect, offset: usize, among: &[usize]) {
        for (row, index) in (0..area.height).zip(among.iter().skip(offset)) {
            let line = Rect {
                y: area.y + row,
                height: 1,
                ..area
            };
            self.add(line, Spot::Row(pane, *index));
        }
    }

    /// Record multi-row entries that are not all of their list: `among` holds
    /// the index of each in it.
    pub fn some_tall(&self, pane: Pane, area: Rect, offset: usize, height: u16, among: &[usize]) {
        self.offsets[pane as usize].set(offset);
        let shown = area.height.div_ceil(height.max(1));
        for (row, index) in (0..shown).zip(among.iter().skip(offset)) {
            let line = Rect {
                y: area.y + row * height,
                height,
                ..area
            };
            self.add(line.intersection(area), Spot::Row(pane, *index));
        }
    }

    pub fn scrolled(&self, pane: Pane, offset: usize) {
        self.offsets[pane as usize].set(offset);
    }

    fn at(&self, column: u16, row: u16, wanted: impl Fn(Spot) -> bool) -> Option<(Rect, Spot)> {
        let spots = self.spots.borrow();
        let mut under = spots.iter().rev();
        under
            .find(|(area, spot)| area.contains(Position::new(column, row)) && wanted(*spot))
            .copied()
    }
}

fn press(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// Act on a mouse event. `None` means it changed nothing, so nothing has to be
/// drawn: moving the pointer sends a steady stream of them.
pub fn event(app: &mut App, event: MouseEvent) -> Option<Action> {
    if let Some(settings) = &mut app.settings {
        let (_, spot) = app.mouse.at(event.column, event.row, |_| true)?;
        return match event.kind {
            MouseEventKind::Down(MouseButton::Left) => settings.mouse(spot, false),
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let Spot::Step(field, _) = spot else {
                    return None;
                };
                let up = event.kind == MouseEventKind::ScrollUp;
                settings.mouse(Spot::Step(field, up), true)
            }
            _ => None,
        };
    }
    let (column, row) = (event.column, event.row);
    match event.kind {
        MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
            let (_, spot) = app.mouse.at(column, row, |spot| {
                matches!(
                    spot,
                    Spot::Pane(_) | Spot::Row(..) | Spot::Progress | Spot::Player
                )
            })?;
            wheel(app, spot, event.kind == MouseEventKind::ScrollDown)
        }
        MouseEventKind::Down(MouseButton::Left) => {
            let hit = app.mouse.at(column, row, |_| true);
            click(app, hit, column)
        }
        MouseEventKind::Down(MouseButton::Right) => {
            let (_, spot) = app.mouse.at(column, row, |_| true)?;
            if app.menu.is_some() || app.details.is_some() || app.settings.is_some() {
                return None;
            }
            // The title is a button of its own, for a left click.
            if matches!(
                spot,
                Spot::Player | Spot::Progress | Spot::Key(KeyCode::Char(' '))
            ) {
                leave_input(app);
                return Some(crate::music::choose_playing(app));
            }
            let Spot::Row(pane @ (Pane::Music | Pane::Search | Pane::Queue), index) = spot else {
                return None;
            };
            leave_input(app);
            select(app, pane, index).then(|| press(app, KeyCode::Char('P')))
        }
        _ => None,
    }
}

fn wheel(app: &mut App, spot: Spot, down: bool) -> Option<Action> {
    let arrow = if down { KeyCode::Down } else { KeyCode::Up };
    match spot {
        Spot::Player | Spot::Progress => {
            // These would be typed into a menu or a text field.
            if app.menu.is_some()
                || app.details.is_some()
                || app.editing
                || app.music.filtering
                || app.narrowing
            {
                return None;
            }
            Some(press(app, KeyCode::Char(if down { '-' } else { '+' })))
        }
        Spot::Pane(Pane::Menu) | Spot::Row(Pane::Menu, _) => {
            if app.menu.as_ref()?.prompt.is_some() {
                return None;
            }
            Some(press(app, arrow))
        }
        Spot::Pane(Pane::Details) | Spot::Row(Pane::Details, _) => {
            app.details.as_ref()?;
            for _ in 0..WHEEL {
                press(app, arrow);
            }
            Some(Action::None)
        }
        Spot::Pane(pane) | Spot::Row(pane, _) => {
            if let Spot::Row(Pane::Search, index) = spot {
                // Another panel of the results starts from the row pointed at.
                if !app.search_panel().contains(&index) {
                    app.search_cursor = index;
                }
            }
            let focus = if pane == Pane::Library {
                Focus::Library
            } else {
                focus(pane)?
            };
            app.step(focus, if down { WHEEL } else { -WHEEL });
            Some(Action::None)
        }
        _ => None,
    }
}

/// The cursor of a pane's list and how many entries it has.
fn list(app: &mut App, pane: Pane) -> Option<(&mut usize, usize)> {
    Some(match pane {
        Pane::Players => (&mut app.player_cursor, app.players.len()),
        Pane::Queue => (&mut app.queue_cursor, app.queue.len()),
        Pane::Search => (&mut app.search_cursor, app.results.len()),
        Pane::Music => (&mut app.music.page.cursor, app.music.page.items.len()),
        Pane::Library => {
            let page = app.music.library_mut()?;
            (&mut page.cursor, page.items.len())
        }
        Pane::Menu | Pane::Details => return None,
    })
}

fn click(app: &mut App, hit: Option<(Rect, Spot)>, column: u16) -> Option<Action> {
    let spot = hit.map(|(_, spot)| spot);
    if let Some(menu) = &mut app.menu {
        return match spot {
            // From a prompt this leads to the menu it came from.
            Some(Spot::Back) if menu.prompt.is_some() => Some(press(app, KeyCode::Esc)),
            // A prompt holds something typed, so only its own keys leave it.
            _ if menu.prompt.is_some() => None,
            Some(Spot::Row(Pane::Menu, index)) if index < menu.visible().len() => {
                menu.cursor = index;
                Some(press(app, KeyCode::Enter))
            }
            Some(Spot::Row(Pane::Menu, _) | Spot::Pane(Pane::Menu)) => None,
            _ => {
                app.menu = None;
                Some(Action::None)
            }
        };
    }
    if app.details.is_some() {
        return match spot {
            Some(Spot::Row(Pane::Details, _) | Spot::Pane(Pane::Details)) => None,
            _ => Some(press(app, KeyCode::Esc)),
        };
    }
    let (area, spot) = hit?;
    // Clicking the field being typed in must not start it over.
    if app.editing && spot == Spot::Key(KeyCode::Char('/')) {
        return None;
    }
    leave_input(app);
    match spot {
        Spot::Row(pane, index) => {
            let again = focus(pane) == Some(app.focus)
                && list(app, pane).is_some_and(|(cursor, _)| *cursor == index);
            if !select(app, pane, index) {
                return None;
            }
            // The sidebar and speaker list act on one click.
            // Elsewhere the first click selects and the next one opens.
            let go = matches!(pane, Pane::Library | Pane::Players);
            // What plays may replace the queue, so a stray click on the row
            // that happens to be selected must not do it.
            let now = Instant::now();
            let double = app.mouse.clicked.take().is_some_and(|(p, i, at)| {
                (p, i) == (pane, index) && now.duration_since(at) <= DOUBLE
            });
            if go || (again && (double || !plays(app, pane))) {
                return Some(press(app, KeyCode::Enter));
            }
            app.mouse.clicked = Some((pane, index, now));
            Some(Action::None)
        }
        Spot::Pane(pane) => {
            // The library only has the keys while it is the open page.
            if pane != Pane::Library {
                show(app, pane);
            }
            Some(Action::None)
        }
        Spot::Back => {
            show(app, Pane::Music);
            app.leave_page();
            Some(Action::None)
        }
        Spot::Browser => {
            show(app, Pane::Music);
            Some(Action::None)
        }
        Spot::Queue => {
            app.focus = if app.showing_queue() {
                app.content
            } else {
                Focus::Queue
            };
            Some(Action::None)
        }
        Spot::Filter(pane) => {
            show(app, pane);
            if pane == Pane::Music {
                if let crate::music::Target::Library { search, .. } = &app.music.page.target {
                    if search.is_some() {
                        return Some(app.music.unfilter());
                    }
                }
            }
            if app.filter(app.focus).is_empty() {
                return Some(app.start_filter());
            }
            app.clear_filter();
            Some(Action::None)
        }
        Spot::Key(code) => Some(press(app, code)),
        Spot::Progress => {
            let ready = app.connected
                && app
                    .players
                    .iter()
                    .any(|p| Some(&p.id) == app.selected_id.as_ref() && p.available);
            if !ready || !app.duration.is_finite() || app.duration <= 0.0 || area.width == 0 {
                return None;
            }
            let part = f64::from(column - area.x) / f64::from(area.width);
            Some(app.seek_to(part * app.duration))
        }
        Spot::Player | Spot::Setting(_) | Spot::Step(..) => None,
    }
}

/// Whether the selected row is something to play rather than to open.
fn plays(app: &App, pane: Pane) -> bool {
    let media = match pane {
        Pane::Music => app.music.page.items.get(app.music.page.cursor),
        Pane::Search => app
            .results
            .get(app.search_cursor)
            .and_then(|track| track.media.as_ref()),
        _ => None,
    };
    media.is_some_and(|media| media.open.is_none())
}

/// Stop typing a search or a filter, as Esc does.
fn leave_input(app: &mut App) {
    app.editing = false;
    app.narrowing = false;
    if app.music.filtering {
        app.music.filtering = false;
        app.music.filter_input.clear();
    }
}

fn focus(pane: Pane) -> Option<Focus> {
    match pane {
        Pane::Players => Some(Focus::Players),
        Pane::Queue => Some(Focus::Queue),
        Pane::Search => Some(Focus::Search),
        Pane::Music | Pane::Library => Some(Focus::Music),
        Pane::Menu | Pane::Details => None,
    }
}

/// Give a pane the keys.
fn show(app: &mut App, pane: Pane) {
    let Some(focus) = focus(pane) else { return };
    if focus == Focus::Players {
        return app.focus_players();
    }
    app.focus = focus;
    if matches!(focus, Focus::Music | Focus::Search) {
        app.content = focus;
    }
}

/// Put the cursor on an entry, unless the list has changed and has none there.
fn select(app: &mut App, pane: Pane, index: usize) -> bool {
    if list(app, pane).is_none_or(|(_, len)| index >= len) {
        return false;
    }
    if pane == Pane::Library {
        app.music.home();
    }
    show(app, pane);
    if let Some((cursor, _)) = list(app, pane) {
        *cursor = index;
    }
    true
}
