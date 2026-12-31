//! The `panes` layout: a library sidebar, one table, and a play bar.
//!
//! It draws the same state as the classic layout and takes the same keys. The
//! library is the browser's home page, so it stays in the sidebar while what
//! was opened from it fills the table, and going back leads to it.
use crate::{
    mouse::{Pane, Spot},
    music::{Media, Target, PAGE_SIZE},
    theme::Palette,
    ui::{self, App, Focus, Search, TrackView},
};
use crossterm::event::KeyCode;
use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Cell, Paragraph, Row, Table, TableState, Wrap},
    Frame,
};

/// From this width the queue has a column of its own beside the table.
const WIDE: u16 = 150;
/// Below this height the search row gives its lines to the table.
const TALL: u16 = 20;

pub fn draw(frame: &mut Frame, app: &mut App, area: Rect) {
    let hints = ui::hint_rows(app, area.width as usize, 2);
    let top = if area.height >= TALL || app.editing {
        3
    } else {
        0
    };
    let rows = Layout::vertical([
        Constraint::Length(top),
        Constraint::Min(3),
        Constraint::Length(6),
        Constraint::Length(hints.len() as u16),
    ])
    .split(area);
    let at_home = app.music.page.target == Target::Home;
    let searching = app.content == Focus::Search || app.focus == Focus::Search || app.editing;
    let covered = app.menu.is_some() || app.details.is_some();
    // The queue fills the table until something else does, and only then needs
    // a column beside it.
    let side = area.width >= WIDE && (!at_home || searching || covered);
    if top > 0 {
        let queue = !covered && (app.showing_queue() || (at_home && !searching));
        draw_top(frame, app, rows[0], queue);
    }
    let columns = Layout::horizontal([
        Constraint::Length((area.width / 5).clamp(18, 28)),
        Constraint::Min(20),
        Constraint::Length(if side {
            (area.width * 3 / 10).clamp(44, 70)
        } else {
            0
        }),
    ])
    .split(rows[1]);
    draw_sidebar(frame, app, columns[0]);

    if covered {
        let inner = pane(frame, columns[1], app.palette, BACK, true);
        if app.menu.is_some() {
            crate::controls::draw(frame, app, inner);
        } else {
            crate::details::draw(frame, app, inner);
        }
        back(app, columns[1], Spot::Back);
    } else if app.showing_queue() && !side {
        draw_queue(frame, app, columns[1], !at_home);
    } else if searching {
        draw_search(frame, app, columns[1]);
    } else if at_home {
        draw_queue(frame, app, columns[1], false);
    } else {
        draw_music(frame, app, columns[1]);
    }
    if side {
        draw_queue(frame, app, columns[2], false);
    }
    draw_playbar(frame, app, rows[2]);
    frame.render_widget(
        Paragraph::new(hints.join("\n")).style(Style::default().fg(app.palette.secondary)),
        rows[3],
    );
}

/// A bordered pane, returning the area inside it. The focused one has the
/// accent colour on its border and title.
pub(crate) fn pane(
    frame: &mut Frame,
    area: Rect,
    palette: Palette,
    title: &str,
    focused: bool,
) -> Rect {
    let colour = if focused {
        palette.accent
    } else {
        palette.secondary
    };
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(colour));
    if !title.is_empty() {
        let title = ui::fit_columns(title, area.width.saturating_sub(4) as usize);
        block = block.title(Span::styled(
            format!(" {title} "),
            Style::default().fg(colour).add_modifier(Modifier::BOLD),
        ));
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// Starts the title of a pane that there is a way back from.
const BACK: &str = "‹ Back";

/// Make that part of the title clickable, with the spaces around it.
fn back(app: &App, area: Rect, spot: Spot) {
    let label = Rect {
        x: area.x + 1,
        width: ui::columns(BACK) as u16 + 2,
        height: 1,
        ..area
    };
    app.mouse.add(label.intersection(area), spot);
}

fn draw_top(frame: &mut Frame, app: &App, area: Rect, queue: bool) {
    let palette = app.palette;
    // A wide window has the queue on screen anyway, and a very narrow one needs
    // the room for the search.
    let button = (60..WIDE).contains(&area.width);
    let parts = Layout::horizontal([
        Constraint::Min(20),
        Constraint::Length(if button { 9 } else { 0 }),
        Constraint::Length(10),
        Constraint::Length(12),
    ])
    .split(area);
    for (area, code) in [
        (parts[0], KeyCode::Char('/')),
        (parts[2], KeyCode::Char('?')),
        (parts[3], KeyCode::F(2)),
    ] {
        app.mouse.add(area, Spot::Key(code));
    }
    if button {
        app.mouse.add(parts[1], Spot::Queue);
    }
    let search = pane(frame, parts[0], palette, "Search", app.editing);
    let dim = Style::default().fg(palette.secondary);
    let line = if app.editing {
        Line::raw(format!("{}▏", app.query))
    } else if app.query.is_empty() {
        Line::styled("Type /", dim)
    } else {
        Line::styled(app.query.as_str(), dim)
    };
    frame.render_widget(Paragraph::new(line), search);
    let boxes = [
        (parts[1], "Queue", "F4", queue),
        (parts[2], "Help", "Type ?", false),
        (parts[3], "Settings", "F2", false),
    ];
    for (area, title, key, on) in boxes.into_iter().skip(usize::from(!button)) {
        let inner = pane(frame, area, palette, title, on);
        frame.render_widget(Paragraph::new(key).style(dim), inner);
    }
}

/// How the cursor row looks: filled in the focused pane, quiet elsewhere.
fn cursor_style(palette: Palette, focused: bool) -> Style {
    if focused {
        palette.filled()
    } else {
        palette.selected()
    }
}

/// Rows of a table with an optional header, keeping the cursor in view.
struct Rows<'a> {
    pane: Pane,
    header: Vec<&'static str>,
    widths: Vec<Constraint>,
    rows: Vec<Row<'a>>,
    /// The index of each row in the whole list, which is what `cursor` is.
    among: Vec<usize>,
    cursor: usize,
    focused: bool,
}

impl Rows<'_> {
    fn draw(self, frame: &mut Frame, app: &App, area: Rect) {
        let palette = app.palette;
        let len = self.rows.len();
        let head = u16::from(!self.header.is_empty()).min(area.height);
        let body = Rect {
            y: area.y + head,
            height: area.height - head,
            ..area
        };
        let mut state = TableState::default()
            .with_offset(app.mouse.offset(self.pane, len, body.height as usize))
            .with_selected((len > 0).then(|| {
                let at = self.among.partition_point(|index| *index < self.cursor);
                at.min(len - 1)
            }));
        let mut table = Table::new(self.rows, self.widths)
            .column_spacing(2)
            .row_highlight_style(cursor_style(palette, self.focused));
        if !self.header.is_empty() {
            table = table.header(
                Row::new(self.header).style(
                    Style::default()
                        .fg(palette.accent)
                        .add_modifier(Modifier::BOLD),
                ),
            );
        }
        frame.render_stateful_widget(table, area, &mut state);
        app.mouse.scrolled(self.pane, state.offset());
        app.mouse.some(self.pane, body, state.offset(), &self.among);
    }
}

fn draw_sidebar(frame: &mut Frame, app: &App, area: Rect) {
    let palette = app.palette;
    let wanted = (app.players.len() as u16).max(1) + 2 + ui::connection_rows(app);
    let parts = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(wanted.min(area.height / 2).max(3)),
    ])
    .split(area);

    let at_home = app.music.page.target == Target::Home;
    let focused = app.focus == Focus::Library || (app.focus == Focus::Music && at_home);
    app.mouse.add(parts[0], Spot::Pane(Pane::Library));
    app.mouse.add(parts[1], Spot::Pane(Pane::Players));
    let library = pane(frame, parts[0], palette, "Library", focused);
    // The home page holds the cursor while it is current, and is first in the
    // history once something was opened from it.
    let home = if at_home {
        &app.music.page
    } else {
        app.music.history.first().unwrap_or(&app.music.page)
    };
    if home.target == Target::Home {
        Rows {
            pane: Pane::Library,
            header: vec![],
            widths: vec![Constraint::Min(1)],
            rows: home
                .items
                .iter()
                .map(|item| Row::new([item.title.as_str()]))
                .collect(),
            among: (0..home.items.len()).collect(),
            cursor: home.cursor,
            focused,
        }
        .draw(frame, app, library);
    }

    let focused = app.focus == Focus::Players;
    let area = pane(frame, parts[1], palette, "Players", focused);
    let rows = app.players.iter().enumerate().map(|(index, player)| {
        let state = if player.available {
            ui::transport(&player.state)
        } else {
            "✕"
        };
        let volume = player.volume.map_or(String::new(), |v| format!("{v}%"));
        let row = Row::new([
            Cell::new(state),
            Cell::new(player.name.as_str()),
            Cell::new(Line::raw(volume).alignment(Alignment::Right)),
        ]);
        // The speaker in use stands out, except under a filled cursor.
        if focused && index == app.player_cursor {
            row
        } else if app.selected_id.as_deref() == Some(player.id.as_str()) {
            row.style(
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            )
        } else if !player.available {
            row.style(Style::default().fg(palette.secondary))
        } else {
            row
        }
    });
    let players = Rows {
        pane: Pane::Players,
        header: vec![],
        widths: vec![
            Constraint::Length(1),
            Constraint::Min(4),
            Constraint::Length(4),
        ],
        rows: rows.collect(),
        among: (0..app.players.len()).collect(),
        cursor: app.player_cursor,
        focused,
    };
    let area = ui::draw_connection(frame, app, area);
    if players.rows.is_empty() {
        if app.connected {
            notice(frame, area, palette, "No players");
        }
    } else {
        players.draw(frame, app, area);
    }
}

fn length(seconds: f64) -> String {
    if seconds > 0.0 {
        ui::duration(seconds)
    } else {
        String::new()
    }
}

/// Text in place of rows, for a pane that has none.
fn notice(frame: &mut Frame, area: Rect, palette: Palette, text: &str) {
    frame.render_widget(
        Paragraph::new(text)
            .style(Style::default().fg(palette.secondary))
            .wrap(Wrap { trim: false }),
        area,
    );
}

/// The album of a queued track, or nothing for what has none, like an episode.
fn queue_album(item: &TrackView) -> &str {
    match &item.media {
        Some(media) if media.kind == "track" => &media.album,
        _ => "",
    }
}

/// A title with its artist after it, in `width` columns. When both do not fit,
/// a long title still leaves the artist two fifths of them.
fn credited(track: &TrackView, width: usize, palette: Palette) -> Line<'static> {
    const BETWEEN: &str = " · ";
    if track.artist.is_empty() {
        return Line::raw(ui::fit_columns(&track.title, width));
    }
    let width = width.saturating_sub(ui::columns(BETWEEN));
    let artist = ui::columns(&track.artist).min(width * 2 / 5);
    let title = ui::fit_columns(&track.title, width - artist);
    let artist = ui::fit_columns(&track.artist, width - ui::columns(&title));
    Line::from(vec![
        Span::raw(title),
        Span::styled(
            format!("{BETWEEN}{artist}"),
            Style::default().fg(palette.secondary),
        ),
    ])
}

const NO_MATCH: &str = "Nothing matches the filter. Esc clears it.";

/// How many rows a pane has, and how many of them its filter leaves.
fn count(app: &App, focus: Focus, shown: usize, all: usize) -> String {
    if app.filter(focus).is_empty() {
        all.to_string()
    } else {
        format!("{shown} of {all}")
    }
}

/// The filter of a pane at the right of its top border: what it is, or how to
/// start one where the title leaves room to say so.
fn filter_label(frame: &mut Frame, app: &App, area: Rect, pane: Pane, focused: bool) {
    let focus = match pane {
        Pane::Queue => Focus::Queue,
        Pane::Search => Focus::Search,
        _ => Focus::Music,
    };
    if area.width < 12 || area.height == 0 {
        return;
    }
    let row = area.y;
    let right = area.right() - 1;
    let free = (area.x + 1..right)
        .rev()
        .take_while(|x| frame.buffer_mut()[(*x, row)].symbol() == "─")
        .count();
    let typing = app.narrowing && focused;
    let filter = app.filter(focus);
    let searched = pane == Pane::Music
        && matches!(
            app.music.page.target,
            Target::Library {
                search: Some(_),
                ..
            }
        );
    let label = if typing || !filter.is_empty() {
        // The filter matters more than the end of a long title.
        let room = free.max(24).min(area.width as usize - 2);
        let cursor = if typing { "▏" } else { "" };
        let around = ui::columns("  Filter:  ✕ ") + cursor.len().min(1);
        // What was typed last is what one wants to see.
        let mut text = filter;
        while ui::columns(text) > room.saturating_sub(around) {
            let mut rest = text.chars();
            rest.next();
            text = rest.as_str();
        }
        format!(" Filter: {text}{cursor} ✕ ")
    } else if searched {
        " Filter ✕ ".into()
    } else {
        " F5 Filter ".into()
    };
    let width = ui::columns(&label);
    if !typing && filter.is_empty() && free < width + 1 {
        return;
    }
    let palette = app.palette;
    let colour = if focused || !filter.is_empty() || searched {
        palette.accent
    } else {
        palette.secondary
    };
    let place = Rect {
        x: right - (width as u16).min(area.width - 2),
        y: row,
        width: (width as u16).min(area.width - 2),
        height: 1,
    };
    frame.render_widget(
        Paragraph::new(label).style(Style::default().fg(colour)),
        place,
    );
    app.mouse.add(place, Spot::Filter(pane));
}

fn draw_queue(frame: &mut Frame, app: &App, area: Rect, covers: bool) {
    let palette = app.palette;
    let focused = app.focus == Focus::Queue;
    app.mouse.add(area, Spot::Pane(Pane::Queue));
    let among = app.visible(Focus::Queue);
    let mut title = format!(
        "Queue · {}",
        count(app, Focus::Queue, among.len(), app.queue.len())
    );
    if covers {
        title = format!("{BACK} · {title}");
        back(app, area, Spot::Browser);
    }
    let outer = area;
    let area = pane(frame, area, palette, &title, focused);
    if app.queue.is_empty() {
        let text = "Nothing queued. Open something from the library, or press / to search.";
        return notice(frame, area, palette, text);
    }
    filter_label(frame, app, outer, Pane::Queue, focused);
    if among.is_empty() {
        return notice(frame, area, palette, NO_MATCH);
    }
    let playing = app.queue_details["current_item"]["queue_item_id"]
        .as_str()
        .unwrap_or_default();
    // Beside the table there is no room for a column of artists, so they follow
    // the titles there.
    let roomy = area.width >= 60;
    // As in a listing of tracks. Until there is room, albums follow the artists.
    let albums = area.width >= 90 && app.queue.iter().any(|track| !queue_album(track).is_empty());
    // What the number, the length and the space around them leave.
    let room = area.width.saturating_sub(3 + 7 + 2 * 2) as usize;
    let rows = among.iter().map(|&index| {
        let track = &app.queue[index];
        let current = !playing.is_empty() && track.id == playing;
        let number = if current {
            "▶".into()
        } else {
            (index + 1).to_string()
        };
        let mut cells = vec![
            Cell::new(Line::raw(number).alignment(Alignment::Right)),
            if roomy {
                Cell::new(track.title.as_str())
            } else {
                Cell::new(credited(track, room, palette))
            },
        ];
        if roomy {
            let album = queue_album(track);
            // Without an album there is nothing to take out of the byline.
            cells.push(Cell::new(match &track.media {
                Some(media) if albums && !album.is_empty() => media.artist.as_str(),
                _ => track.artist.as_str(),
            }));
            if albums {
                cells.push(Cell::new(album));
            }
        }
        cells.push(Cell::new(length(track.duration)));
        let row = Row::new(cells);
        if current && !(focused && index == app.queue_cursor) {
            row.style(Style::default().fg(palette.accent))
        } else {
            row
        }
    });
    let mut header = vec!["  #", "Title"];
    let mut widths = vec![Constraint::Length(3), Constraint::Fill(3)];
    if roomy {
        header.push("Artist");
        widths.push(Constraint::Fill(2));
    }
    if albums {
        header.push("Album");
        widths.push(Constraint::Fill(2));
    }
    header.push("Length");
    widths.push(Constraint::Length(7));
    Rows {
        header,
        widths,
        rows: rows.collect(),
        among: among.clone(),
        pane: Pane::Queue,
        cursor: app.queue_cursor,
        focused,
    }
    .draw(frame, app, area);
}

fn mark(selected: bool, favorite: bool) -> &'static str {
    match (selected, favorite) {
        (true, true) => "✓♥",
        (true, false) => "✓",
        (false, true) => " ♥",
        _ => "",
    }
}

fn draw_search(frame: &mut Frame, app: &App, area: Rect) {
    let palette = app.palette;
    let focused = app.focus == Focus::Search && !app.editing;
    app.mouse.add(area, Spot::Pane(Pane::Search));
    back(app, area, Spot::Browser);
    let among = app.visible(Focus::Search);
    let mut title = match app.search {
        // How many there are is not known yet.
        Search::Waiting(_) | Search::Failed(_) => format!("{BACK} · Results"),
        _ => format!(
            "{BACK} · Results · {}",
            count(app, Focus::Search, among.len(), app.results.len())
        ),
    };
    if !app.search_selection.is_empty() {
        title.push_str(&format!(" · {} selected", app.search_selection.len()));
    }
    let outer = area;
    let area = pane(frame, area, palette, &title, focused);
    if app.results.is_empty() {
        return notice(
            frame,
            area,
            palette,
            app.search
                .note()
                .as_deref()
                .unwrap_or("Press / to search every provider."),
        );
    }
    filter_label(frame, app, outer, Pane::Search, focused);
    if among.is_empty() {
        return notice(frame, area, palette, NO_MATCH);
    }
    let rows = among.iter().map(|&index| {
        let track: &TrackView = &app.results[index];
        let media = track.media.as_ref();
        let selected = media.is_some_and(|media| app.search_selection.contains(&media.uri));
        Row::new([
            Cell::new(mark(selected, media.is_some_and(|media| media.favorite))),
            Cell::new(track.title.as_str()),
            Cell::new(track.artist.as_str()),
            Cell::new(media.map_or(String::new(), |media| media.kind.replace('_', " "))),
        ])
    });
    Rows {
        pane: Pane::Search,
        header: vec!["", "Title", "Artist", "Type"],
        widths: vec![
            Constraint::Length(2),
            Constraint::Fill(3),
            Constraint::Fill(2),
            Constraint::Length(15),
        ],
        rows: rows.collect(),
        among,
        cursor: app.search_cursor,
        focused,
    }
    .draw(frame, app, area);
}

/// What the browser's title says about the page beside its name.
fn listing(app: &App) -> String {
    let page = &app.music.page;
    let mut title = page.title.clone();
    if !page.selected.is_empty() {
        title.push_str(&format!(" · {} selected", page.selected.len()));
    }
    if let Target::Library {
        offset,
        search,
        order,
        ..
    } = &page.target
    {
        if let Some(search) = search {
            title.push_str(&format!(" · filter \"{search}\""));
        }
        title.push_str(&format!(" · {}", order.label()));
        if *offset >= PAGE_SIZE || page.next.is_some() {
            title.push_str(&format!(" · page {}", *offset / PAGE_SIZE + 1));
        }
    }
    title
}

fn draw_music(frame: &mut Frame, app: &App, area: Rect) {
    let palette = app.palette;
    let browser = &app.music;
    let focused = app.focus == Focus::Music;
    app.mouse.add(area, Spot::Pane(Pane::Music));
    back(app, area, Spot::Back);
    let mut title = format!("{BACK} · {}", listing(app));
    let among = app.visible(Focus::Music);
    if !app.filter(Focus::Music).is_empty() {
        let all = browser.page.items.len();
        title.push_str(&format!(" · {} of {all}", among.len()));
    }
    let outer = area;
    let mut area = pane(frame, area, palette, &title, focused);
    if !browser.filtering && !browser.loading && browser.error.is_empty() {
        let searched = matches!(
            &browser.page.target,
            Target::Library {
                search: Some(_),
                ..
            }
        );
        if searched || !browser.page.items.is_empty() {
            filter_label(frame, app, outer, Pane::Music, focused);
        }
    }
    if browser.filtering {
        let rows = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(area);
        frame.render_widget(
            Paragraph::new(format!(
                "Filter: {}▏  [Enter apply · Esc cancel]",
                browser.filter_input
            )),
            rows[0],
        );
        area = rows[1];
    }
    if browser.loading {
        return notice(frame, area, palette, "Loading…");
    } else if !browser.error.is_empty() {
        let text = format!("{}\n\nr retries · Backspace goes back", browser.error);
        return notice(frame, area, palette, &text);
    } else if browser.page.items.is_empty() {
        return notice(frame, area, palette, "Nothing here. Backspace goes back.");
    } else if among.is_empty() {
        return notice(frame, area, palette, NO_MATCH);
    }

    let items = &browser.page.items;
    let tracks = items.iter().all(|item| item.kind == "track");
    let timed = items.iter().any(|item| item.duration > 0.0);
    // Every track of an album page names the same album.
    let albums = tracks
        && area.width >= 90
        && !matches!(browser.page.target, Target::Album { .. })
        && items.iter().any(|item| !item.album.is_empty());
    let first = match &browser.page.target {
        Target::Library { offset, .. } => *offset,
        _ => 0,
    };
    let rows = among.iter().map(|&index| {
        let item: &Media = &items[index];
        let number = (first + index + 1).to_string();
        let selected = browser.page.selected.contains(&item.uri);
        let mut cells = vec![
            Cell::new(Line::raw(number).alignment(Alignment::Right)),
            Cell::new(mark(selected, item.favorite)),
            Cell::new(item.title.as_str()),
            Cell::new(if tracks && !item.artist.is_empty() {
                item.artist.as_str()
            } else if item.kind == "folder" && item.detail == "Enter to browse" {
                ""
            } else {
                item.detail.as_str()
            }),
        ];
        if albums {
            cells.push(Cell::new(item.album.as_str()));
        }
        if timed {
            cells.push(Cell::new(length(item.duration)));
        }
        let row = Row::new(cells);
        if item.available {
            row
        } else {
            row.style(
                Style::default()
                    .fg(palette.secondary)
                    .add_modifier(Modifier::CROSSED_OUT),
            )
        }
    });
    let mut header = vec![
        "   #",
        "",
        "Title",
        if tracks { "Artist" } else { "Details" },
    ];
    let mut widths = vec![
        Constraint::Length(4),
        Constraint::Length(2),
        Constraint::Fill(3),
        Constraint::Fill(2),
    ];
    if albums {
        header.push("Album");
        widths.push(Constraint::Fill(2));
    }
    if timed {
        header.push("Length");
        widths.push(Constraint::Length(7));
    }
    Rows {
        header,
        widths,
        rows: rows.collect(),
        among,
        pane: Pane::Music,
        cursor: browser.page.cursor,
        focused,
    }
    .draw(frame, app, area);
}

/// The buttons of the player that fit in `width`: what each says, the key it
/// stands for and whether what it switches is on. Without the mouse they would
/// do nothing, so there are none.
fn buttons(app: &App, width: u16) -> Vec<(&'static str, KeyCode, bool)> {
    if !app.mouse.enabled {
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
        // The title of the player has these two, and the menu the third.
        buttons.drain(3..6);
    }
    if !fits(&buttons) {
        buttons.clear();
    }
    buttons
}

fn draw_playbar(frame: &mut Frame, app: &mut App, area: Rect) {
    app.mouse.add(area, Spot::Player);
    let palette = app.palette;
    let dim = Style::default().fg(palette.secondary);
    let player = app.shown_player();
    let state = player.map_or("", |p| p.state.as_str()).to_owned();
    let mut title = match player {
        Some(p) if !p.available => format!("{} (unavailable)", p.name),
        Some(p) => p.name.clone(),
        None => "No player selected".into(),
    };
    if !app.queue_id.is_empty() && app.queue_details["is_dynamic"] != true {
        let shuffle = app.queue_details["shuffle_enabled"] == true;
        let repeat = match app.queue_details["repeat_mode"].as_str() {
            Some("all") => "All",
            Some("one") => "One",
            _ => "Off",
        };
        let shuffle = if shuffle { "On" } else { "Off" };
        for (label, key) in [
            (format!("Shuffle: {shuffle}"), 'z'),
            (format!("Repeat: {repeat}"), 'l'),
        ] {
            title.push_str(" | ");
            // The title starts after the corner and a space.
            let label_area = Rect {
                x: area.x + 2 + ui::columns(&title) as u16,
                y: area.y,
                width: label.len() as u16,
                height: 1,
            };
            app.mouse
                .add(label_area.intersection(area), Spot::Key(KeyCode::Char(key)));
            title.push_str(&label);
        }
    }
    match player {
        Some(p) if p.details["volume_muted"] == true => title.push_str(" | Muted"),
        Some(p) => {
            if let Some(volume) = p.volume {
                title.push_str(&format!(" | Volume: {volume}%"));
            }
        }
        None => {}
    }
    if let Some(sleep) = &app.sleep {
        title.push_str(&format!(" | {sleep}"));
    }
    let mut inner = pane(frame, area, palette, &title, false);
    let quality = crate::presentation::quality(&app.queue_details, app.selected_id.as_deref());
    // In the border, where no long title or message takes its place. As much of
    // it as fits there.
    let quality = (1..=quality.len())
        .rev()
        .map(|parts| quality[..parts].concat())
        .find(|text| ui::columns(text) + 6 <= area.width as usize);
    if let Some(quality) = quality {
        let width = ui::columns(&quality) as u16 + 2;
        if area.height > 1 {
            let label = Rect {
                x: area.right() - width - 2,
                y: area.bottom() - 1,
                width,
                height: 1,
            };
            frame.render_widget(Paragraph::new(format!(" {quality} ")).style(dim), label);
        }
    }

    if let Some(art) = &app.artwork {
        let pixels = app.renderer.draws_pixels();
        let cell = app.cell.filter(|_| pixels);
        let (width, height) = crate::artwork::square(inner.width / 4, inner.height, cell);
        let parts = Layout::horizontal([Constraint::Length(width), Constraint::Min(10)])
            .spacing(1)
            .split(inner);
        if pixels {
            // Written after the frame; the cells are only claimed here.
            app.artwork_area = Some(Rect { height, ..parts[0] });
        } else {
            frame.render_widget(Paragraph::new(art.half_blocks(width, height)), parts[0]);
        }
        inner = parts[1];
    }
    let rows = Layout::vertical([Constraint::Length(3), Constraint::Length(1)]).split(inner);

    // The spectrum shares the rows of the text, and only when there is
    // something to hear on this computer.
    let mut text = rows[0];
    if app.shows_spectrum() && text.width >= 80 {
        let parts = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
            .spacing(2)
            .split(text);
        if ui::spectrum(app, parts[1].width).is_none() {
            app.animating = true;
            crate::visualizer::render(
                frame,
                parts[1],
                palette,
                &app.visualizer,
                None,
                app.spectrum_style,
            );
            text = parts[0];
        }
    }
    let (track, scrolling) =
        ui::marquee(&app.title, text.width.saturating_sub(2) as usize, app.tick);
    app.scrolling |= scrolling;
    let mut byline = vec![Span::raw(app.artist.as_str())];
    if let Some(chapter) =
        crate::chapters::label(app.chapters.current(&app.queue_details), app.elapsed)
    {
        byline.push(Span::styled(format!(" · {chapter}"), dim));
    }
    let status = ui::status_line(app);
    let status_style = ui::status_style(app);
    let mut below = Line::styled(status.clone(), status_style);
    let buttons = buttons(app, text.width);
    let wide: usize = buttons.iter().map(|(label, ..)| label.len() + 1).sum();
    if wide > 0 {
        let start = (text.width as usize - (wide - 1)) / 2;
        let mut x = text.x + start as u16;
        let mut row = vec![Span::raw(" ".repeat(start))];
        if ui::columns(&status) + 2 <= start {
            let gap = start - ui::columns(&status);
            row = vec![
                Span::styled(status, status_style),
                Span::raw(" ".repeat(gap)),
            ];
        } else {
            // A long message, such as an error, is shown whole above them.
            byline = vec![Span::styled(status, status_style)];
        }
        for (label, code, on) in buttons {
            let button = Rect {
                x,
                y: text.y + 2,
                width: label.len() as u16,
                height: 1,
            };
            app.mouse.add(button.intersection(area), Spot::Key(code));
            x += button.width + 1;
            let colour = if on {
                palette.accent
            } else {
                palette.foreground
            };
            row.push(Span::styled(label, Style::default().fg(colour)));
            row.push(Span::raw(" "));
        }
        below = Line::from(row);
    }
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                format!("{} {track}", ui::transport(&state)),
                Style::default()
                    .fg(palette.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Line::from(byline),
            below,
        ]),
        text,
    );

    app.mouse
        .add(Rect { height: 1, ..text }, Spot::Key(KeyCode::Char(' ')));
    let left = (app.duration - app.elapsed).max(0.0);
    let time = format!(
        "{}/{} (-{}) ",
        ui::duration(app.elapsed),
        ui::duration(app.duration),
        ui::duration(left)
    );
    let bar = (rows[1].width as usize).saturating_sub(ui::columns(&time));
    app.mouse.add(
        Rect {
            x: rows[1].right() - bar as u16,
            width: bar as u16,
            ..rows[1]
        },
        Spot::Progress,
    );
    let filled = (ui::progress(app) * bar as f64).round() as usize;
    // Blocks are what one asks for with a font that has no braille.
    let (played, rest) = if app.spectrum_style == crate::config::Spectrum::Blocks {
        ("━", "─")
    } else {
        ("⣿", "⣉")
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw(time),
            Span::styled(played.repeat(filled), Style::default().fg(palette.accent)),
            Span::styled(rest.repeat(bar - filled), dim),
        ])),
        rows[1],
    );
}
