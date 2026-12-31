//! The `panes` layout. All names here are invented.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ma_tui::{
    config::Layout,
    music::{Media, Target},
    ui::{self, Action, App, Focus, PlayerView, TrackView},
};
use serde_json::json;

fn track(number: usize) -> Media {
    Media::parse(
        &json!({
            "name": format!("Song {number}"), "item_id": number.to_string(),
            "provider": "library", "uri": format!("library://track/{number}"),
            "duration": 180 + number, "artists": [{"name": "First"}, {"name": "Second"}],
            "album": {"name": "Some album"},
        }),
        "track",
    )
}

fn app() -> App {
    App {
        layout: Layout::Panes,
        key_hints: false,
        focus: Focus::Music,
        connected: true,
        status: "Connected".into(),
        selected_id: Some("office".into()),
        players: vec![PlayerView {
            id: "office".into(),
            name: "Office".into(),
            available: true,
            state: "playing".into(),
            volume: Some(14),
            ..Default::default()
        }],
        title: "Queued 2".into(),
        elapsed: 60.0,
        duration: 180.0,
        queue: (1..=3)
            .map(|number| TrackView {
                id: number.to_string(),
                title: format!("Queued {number}"),
                duration: 180.0,
                ..Default::default()
            })
            .collect(),
        queue_details: json!({"current_item": {"queue_item_id": "2"}}),
        ..Default::default()
    }
}

fn screen(app: &mut App, width: u16, height: u16) -> Vec<String> {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    let cells = &terminal.backend().buffer().content;
    cells
        .chunks(width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect()
}

fn press(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn row(rows: &[String], text: &str) -> usize {
    rows.iter()
        .position(|row| row.contains(text))
        .unwrap_or_else(|| panic!("{text} is not on screen:\n{}", rows.join("\n")))
}

/// Open the first library entry and answer it with `items`.
fn open(app: &mut App, items: Vec<Media>) {
    assert!(matches!(press(app, KeyCode::Enter), Action::Browse { .. }));
    let generation = app.music.generation;
    app.music.apply(generation, Ok((items, None)));
}

#[test]
fn every_item_takes_one_line_with_its_own_columns() {
    let mut app = app();
    open(&mut app, (1..=5).map(track).collect());
    let rows = screen(&mut app, 134, 34);
    for number in 1..5 {
        assert_eq!(
            row(&rows, &format!("Song {number} ")) + 1,
            row(&rows, &format!("Song {} ", number + 1))
        );
    }
    let first = &rows[row(&rows, "Song 1 ")];
    for column in ["First, Second", "Some album", "3:01"] {
        assert!(first.contains(column), "{first}");
    }
    // The player is at the bottom, below the table, with its state in the title.
    let bar = row(&rows, "Office | Volume: 14%");
    assert_eq!(bar, rows.len() - 6);
    assert!(rows[bar + 4].contains("1:00/3:00 (-2:00)"));
}

#[test]
fn the_library_stays_beside_what_was_opened_from_it() {
    let mut app = app();
    let rows = screen(&mut app, 134, 34);
    row(&rows, "Continue listening");
    assert!(
        rows[row(&rows, " 3:00 ")].contains("Queued 1"),
        "the queue shows until something is opened"
    );

    open(&mut app, vec![track(1)]);
    let _ = app.music.navigate(Target::RecentlyAdded, "Deeper".into());
    let rows = screen(&mut app, 134, 34);
    row(&rows, "Continue listening");
    row(&rows, "Deeper");
    assert!(!rows.concat().contains("Queued 1"));

    press(&mut app, KeyCode::Char('b'));
    assert!(app.music.page.target == Target::Home, "b leads back to it");
    assert!(app.music.history.is_empty());
}

#[test]
fn a_wide_window_keeps_the_queue_beside_the_table() {
    let mut app = app();
    open(&mut app, vec![track(1)]);
    let line = screen(&mut app, 200, 40);
    let line = &line[row(&line, "Song 1 ")];
    assert!(line.contains("Queued 1"), "{line}");

    // A narrow one swaps them.
    app.focus = Focus::Queue;
    let rows = screen(&mut app, 110, 30);
    assert!(rows[row(&rows, "Queued 2")].contains('▶'));
    assert!(!rows.concat().contains("Song 1 "));
}

#[test]
fn tab_skips_search_until_there_are_results() {
    let mut app = app();
    app.focus = Focus::Queue;
    press(&mut app, KeyCode::Tab);
    assert!(app.focus == Focus::Players);
    press(&mut app, KeyCode::BackTab);
    assert!(app.focus == Focus::Queue);
    app.results = vec![TrackView::default()];
    press(&mut app, KeyCode::Tab);
    assert!(app.focus == Focus::Search);
}

#[test]
fn every_view_draws_at_every_size() {
    for (width, height) in [
        (50, 16),
        (60, 19),
        (80, 24),
        (149, 30),
        (150, 20),
        (280, 70),
    ] {
        let mut app = app();
        app.artwork = Some(ma_tui::artwork::test_pattern(64));
        screen(&mut app, width, height);
        open(
            &mut app,
            vec![track(1), Media::folder("Folder", Target::InProgress)],
        );
        screen(&mut app, width, height);
        app.music.filtering = true;
        screen(&mut app, width, height);
        app.music.filtering = false;
        app.menu = Some(ma_tui::controls::Menu::new(&app));
        screen(&mut app, width, height);
        app.menu = None;
        press(&mut app, KeyCode::Char('/'));
        press(&mut app, KeyCode::Char('x'));
        let rows = screen(&mut app, width, height);
        assert!(rows.concat().contains("x▏"), "the query is always visible");
        app.players.clear();
        app.queue.clear();
        app.key_hints = true;
        screen(&mut app, width, height);
    }
}

#[test]
fn panes_keeps_menu_hints_when_key_hints_are_off() {
    let mut app = app();
    app.key_hints = false;
    app.menu = Some(ma_tui::controls::Menu::new(&app));
    let rows = screen(&mut app, 120, 30);
    let bottom = rows.last().unwrap();
    assert!(
        bottom.contains("Esc") && bottom.contains("Enter"),
        "menu hints should still show when key_hints is false:\n{}",
        rows.join("\n")
    );
}

#[test]
fn panes_shows_meaningful_folder_details_but_hides_generic_placeholder() {
    let mut app = app();
    let top_tracks = Media::folder(
        "Top tracks",
        Target::ArtistTracks {
            id: "1".into(),
            provider: "library".into(),
        },
    );
    let mut appears_on = Media::folder(
        "Appears on",
        Target::AppearsOn {
            id: "1".into(),
            provider: "library".into(),
        },
    );
    appears_on.detail = "3 albums".into();
    open(&mut app, vec![top_tracks, appears_on]);
    let rows = screen(&mut app, 134, 34);
    let top_row = &rows[row(&rows, "Top tracks")];
    assert!(
        !top_row.contains("Enter to browse"),
        "generic placeholder should stay hidden: {top_row}"
    );
    let appears_row = &rows[row(&rows, "Appears on")];
    assert!(
        appears_row.contains("3 albums"),
        "folder count should be visible in panes: {appears_row}"
    );
}
