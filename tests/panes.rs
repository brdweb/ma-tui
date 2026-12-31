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

#[test]
fn tab_reaches_the_library_and_leaves_the_open_page_alone() {
    let mut app = app();
    let around = |app: &mut App, code| -> Vec<&'static str> {
        let mut seen = Vec::new();
        for _ in 0..8 {
            press(app, code);
            seen.push(match app.focus {
                Focus::Players => "players",
                Focus::Music => "music",
                Focus::Queue => "queue",
                Focus::Search => "search",
                Focus::Library => "library",
            });
        }
        seen
    };
    // With nothing open the browser is the library.
    let home = [
        "queue", "players", "music", "queue", "players", "music", "queue", "players",
    ];
    assert_eq!(around(&mut app, KeyCode::Tab), home);
    app.focus = Focus::Music;

    let _ = app.music.navigate(Target::RecentlyAdded, "Recent".into());
    let generation = app.music.generation;
    app.music
        .apply(generation, Ok(((0..5).map(track).collect(), None)));
    app.music.page.cursor = 3;
    let open = [
        "queue", "library", "players", "music", "queue", "library", "players", "music",
    ];
    assert_eq!(around(&mut app, KeyCode::Tab), open);
    let back = [
        "players", "library", "queue", "music", "players", "library", "queue", "music",
    ];
    assert_eq!(around(&mut app, KeyCode::BackTab), back);

    // Moving in the library changes nothing until something is opened.
    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::BackTab);
    assert!(app.focus == Focus::Library);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.music.library_mut().unwrap().cursor, 2);
    assert!(app.music.page.target == Target::RecentlyAdded && app.music.page.cursor == 3);
    row(&screen(&mut app, 120, 30), "Song 4");
    press(&mut app, KeyCode::Esc);
    assert!(app.focus == Focus::Music && app.music.page.target == Target::RecentlyAdded);
    app.focus = Focus::Library;
    let opened = press(&mut app, KeyCode::Enter);
    assert!(matches!(opened, Action::Browse { .. }) && app.focus == Focus::Music);
    assert_eq!(app.music.history.len(), 1);

    // From search results over the bare library, too, and they stay.
    app.music.home();
    app.results = vec![TrackView {
        title: "Found".into(),
        ..Default::default()
    }];
    (app.focus, app.content) = (Focus::Search, Focus::Search);
    press(&mut app, KeyCode::Tab);
    assert!(app.focus == Focus::Library);
    row(&screen(&mut app, 120, 30), "Found");
    let found = [
        "players", "queue", "search", "library", "players", "queue", "search", "library",
    ];
    assert_eq!(around(&mut app, KeyCode::Tab), found);
}

#[test]
fn the_player_before_stays_until_the_new_queue_is_there() {
    use ma_tui::{api::Queue, controller::Update, presentation::apply};
    use std::time::{Duration, Instant};
    for layout in [Layout::Panes, Layout::Classic] {
        let start = || {
            let mut app = app();
            app.layout = layout;
            app.queue_id = "office-queue".into();
            app.queue_details = json!({"shuffle_enabled": true, "repeat_mode": "all",
                "current_item": {"name": "Queued 2", "media_item": {"name": "Queued 2"}}});
            app.players.push(PlayerView {
                id: "kitchen".into(),
                name: "Kitchen".into(),
                available: true,
                ..Default::default()
            });
            app.focus = Focus::Players;
            app.player_cursor = 1;
            let action = app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            assert_eq!(action, Action::Select("kitchen".into()));
            app
        };
        let mut app = start();
        let text = screen(&mut app, 140, 40).join("\n");
        assert!(text.contains("Queued 2"), "{text}");
        assert!(!text.contains("Loading queue"), "{text}");
        if layout == Layout::Panes {
            assert!(
                text.contains("Office | Shuffle: On | Repeat: All"),
                "{text}"
            );
        }
        // Nothing but the drawing may use it: the keys are for the new player.
        assert_eq!(app.selected_id.as_deref(), Some("kitchen"));
        assert!(app.queue.is_empty() && app.queue_id.is_empty());

        // An answer about the player before is not what it waits for.
        apply(&mut app, Update::Queue("office".into(), Err("gone".into())));
        assert!(app.leaving.is_some());
        let queue = Queue {
            id: "kitchen-queue".into(),
            current_title: "Another song".into(),
            ..Default::default()
        };
        apply(&mut app, Update::Queue("kitchen".into(), Ok(queue)));
        let text = screen(&mut app, 140, 40).join("\n");
        assert!(text.contains("Another song"), "{text}");
        assert!(!text.contains("Queued 2"), "{text}");

        // It does not pass for the new one when that takes long.
        let mut app = start();
        assert!(!app.expire_leaving(Instant::now()));
        assert!(app.expire_leaving(Instant::now() + Duration::from_secs(1)));
        let text = screen(&mut app, 140, 40).join("\n");
        assert!(text.contains("Loading queue"), "{text}");
        assert!(!text.contains("Queued 2"), "{text}");
    }
}

#[test]
fn the_players_say_when_there_is_no_connection() {
    use ma_tui::{controller::Update, presentation::apply};
    for layout in [Layout::Panes, Layout::Classic] {
        // Before the first answer nothing has gone wrong yet.
        let mut app = App {
            layout,
            ..App::default()
        };
        let text = screen(&mut app, 140, 40).join("\n");
        assert!(text.contains("Connecting…"), "{text}");
        assert!(!text.contains("No players"), "{text}");

        apply(&mut app, Update::Offline("timeout".into()));
        let text = screen(&mut app, 140, 40).join("\n");
        assert!(text.contains("Not connected, retrying…"), "{text}");
        assert!(!text.contains("Connecting…"), "{text}");

        // The last known players stay listed below it.
        let mut app = self::app();
        app.layout = layout;
        apply(&mut app, Update::Offline("timeout".into()));
        let rows = screen(&mut app, 140, 40);
        let row = |text: &str| rows.iter().position(|row| row.contains(text));
        assert!(row("Not connected, retrying…") < row("Office"), "{rows:#?}");
        assert!(row("Not connected, retrying…").is_some());

        apply(&mut app, Update::Players(Vec::new()));
        let text = screen(&mut app, 140, 40).join("\n");
        assert!(!text.contains("Not connected"), "{text}");
        assert_eq!(
            text.contains("No players"),
            layout == Layout::Panes,
            "{text}"
        );
    }
}

#[test]
fn a_search_says_that_it_runs_and_when_it_finds_nothing() {
    use ma_tui::{
        api::Track,
        controller::Update,
        presentation::{apply, not_sent, sent},
    };
    let typed = |app: &mut App, text: &str| {
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    };
    let mut app = app();
    let search = |app: &mut App, text: &str| {
        press(app, KeyCode::Char('/'));
        app.query.clear();
        typed(app, text);
        let action = press(app, KeyCode::Enter);
        assert_eq!(action, Action::Search(text.into()));
        sent(app, &action, std::time::Instant::now());
        action
    };
    let shows = |app: &mut App, text: &str| {
        for layout in [Layout::Panes, Layout::Classic] {
            app.layout = layout;
            let rows = screen(app, 120, 30);
            assert!(rows.iter().any(|row| row.contains(text)), "{rows:#?}");
        }
        app.layout = Layout::Panes;
    };
    search(&mut app, "first");
    shows(&mut app, "Searching for “first”…");
    // Another command clears the status line, but the search still runs.
    app.status.clear();
    shows(&mut app, "Searching for “first”…");

    // The answer to a search that was replaced says nothing about this one.
    search(&mut app, "second");
    apply(&mut app, Update::Search("first".into(), Ok(vec![])));
    shows(&mut app, "Searching for “second”…");
    // Typing the next one does not lose the answer either.
    press(&mut app, KeyCode::Char('/'));
    typed(&mut app, " more");
    apply(&mut app, Update::Search("second".into(), Ok(vec![])));
    press(&mut app, KeyCode::Esc);
    shows(&mut app, "Nothing found for “second”.");

    let action = search(&mut app, "third");
    apply(
        &mut app,
        Update::Search("third".into(), Err("No connection".into())),
    );
    shows(&mut app, "Search failed: No connection.");
    not_sent(&mut app, &action);
    shows(&mut app, "Search failed: Busy.");

    search(&mut app, "fourth");
    let found = Track {
        title: "Song".into(),
        ..Default::default()
    };
    apply(&mut app, Update::Search("fourth".into(), Ok(vec![found])));
    shows(&mut app, "Song");
    let rows = screen(&mut app, 120, 30);
    assert!(!rows.iter().any(|row| row.contains("Searching")));
}

#[test]
fn the_spectrum_can_be_turned_off() {
    use ma_tui::config::Spectrum;
    let analyzer = ma_tui::visualizer::Analyzer::new();
    for layout in [Layout::Panes, Layout::Classic] {
        let mut app = app();
        app.layout = layout;
        app.spectrum = Some(analyzer.clone());
        assert!(app.shows_spectrum());
        app.spectrum_style = Spectrum::Off;
        assert!(!app.shows_spectrum());
        let without = screen(&mut app, 130, 40);
        // Nothing keeps the screen redrawing either.
        assert!(!app.animating);
        app.spectrum = None;
        assert_eq!(screen(&mut app, 130, 40), without);
    }
}

#[test]
fn the_queue_beside_the_table_names_the_artists() {
    let mut app = app();
    app.queue[0].artist = "Short Name".into();
    app.queue[2].title = "A title that is much too long for the narrow queue".into();
    app.queue[2].artist = "An artist with a long name as well".into();
    open(&mut app, vec![track(1)]);
    for width in [150, 200] {
        let rows = screen(&mut app, width, 40);
        assert!(rows.concat().contains("Queued 1 · Short Name"));
        // Without an artist there is nothing to separate.
        assert!(!rows.concat().contains("Queued 2 ·"));
        // Neither pushes the other out, nor the length after them.
        let line = &rows[row(&rows, "A title that")];
        assert!(line.contains("… · An artist"), "{line}");
        assert!(line.contains("3:00"), "{line}");
    }
}

#[test]
fn a_roomy_queue_has_a_column_of_albums() {
    let mut app = app();
    app.focus = Focus::Queue;
    let header = |rows: &[String]| rows[row(rows, "Length")].clone();
    // Nothing queued names an album, so there is no empty column.
    assert!(!header(&screen(&mut app, 140, 34)).contains("Album"));

    app.queue[0].media = Some(track(1));
    app.queue[0].artist = "First, Second · Some album".into();
    app.queue[2].media = Some(Media::parse(
        &json!({"name": "Queued 3", "media_type": "podcast_episode",
            "podcast": {"name": "Some show"}}),
        "track",
    ));
    app.queue[2].artist = "Some show".into();
    let rows = screen(&mut app, 140, 34);
    let head = header(&rows);
    let line = &rows[row(&rows, "Queued 1")];
    assert!(!line.contains("Second · "), "{line}");
    // Cells are compared by column, as the borders take several bytes.
    let at = |line: &str, text: &str| line[..line.find(text).unwrap()].chars().count();
    assert_eq!(at(line, "First, Second"), at(&head, "Artist"));
    assert_eq!(at(line, "Some album"), at(&head, "Album"));
    // An episode has no album, and keeps its show.
    let line = &rows[row(&rows, "Queued 3")];
    assert_eq!(at(line, "Some show"), at(&head, "Artist"));

    // With less room the album follows the artists.
    let rows = screen(&mut app, 100, 34);
    assert!(!header(&rows).contains("Album"));
    assert!(rows[row(&rows, "Queued 1")].contains("First, Second · Some"));
}

#[test]
fn the_play_bar_names_the_quality_in_its_border() {
    let mut app = app();
    let last = |app: &mut App| screen(app, 100, 30).pop().unwrap();
    assert!(!last(&mut app).contains("kHz"));
    app.queue_details = json!({"current_item": {"streamdetails": {"audio_format": {
        "content_type": "flac", "sample_rate": 96000, "bit_depth": 24, "channels": 2
    }}}});
    app.title = "A long title ".repeat(20);
    app.status = "Failed ".repeat(30);
    let line = last(&mut app);
    assert!(line.ends_with("─ FLAC 96 kHz 24-bit ─╯"), "{line}");

    // Where it comes from is in front, unless that is not wanted.
    app.queue_details["current_item"]["streamdetails"]["provider"] = json!("qobuz--x");
    let line = last(&mut app);
    assert!(line.ends_with("─ Qobuz · FLAC 96 kHz 24-bit ─╯"), "{line}");
    app.source = ma_tui::config::Source::Off;

    // What does not fit is left out from the end.
    app.queue_details["current_item"]["streamdetails"]["audio_processing"] = json!({
        "queue_processing": {"normalization": {"mode": "dynamic"}},
        "outputs": [{"output_format": {"content_type": "flac", "sample_rate": 48000, "bit_depth": 16}}]
    });
    for (width, end) in [
        (
            100,
            "─ FLAC 96 kHz 24-bit → FLAC 48 kHz 16-bit · levelled ─╯",
        ),
        (50, "─ FLAC 96 kHz 24-bit → FLAC 48 kHz 16-bit ─╯"),
    ] {
        let line = screen(&mut app, width, 30).pop().unwrap();
        assert!(line.ends_with(end), "{line}");
    }
    app.audio_details = false;
    assert!(!last(&mut app).contains("kHz"));
}

#[test]
fn sources_are_shown_as_configured() {
    use ma_tui::config::Source;
    let mapped = |index: usize, domains: &[&str]| {
        let mappings: Vec<_> = domains
            .iter()
            .map(|d| json!({"provider_domain": d, "provider_instance": format!("{d}--x")}))
            .collect();
        Media::parse(
            &json!({"name": format!("Song {index}"), "item_id": index.to_string(),
                "provider": "library", "uri": format!("library://track/{index}"),
                "artists": [{"name": "Somebody"}], "provider_mappings": mappings}),
            "track",
        )
    };
    let items = vec![
        mapped(0, &["spotify", "plex"]),
        mapped(1, &["opensubsonic"]),
    ];
    let mut app = App {
        layout: Layout::Panes,
        connected: true,
        focus: Focus::Music,
        content: Focus::Music,
        artist: "Somebody".into(),
        ..Default::default()
    };
    app.queue_details = json!({"current_item": {"streamdetails": {"provider": "spotify--x"}}});
    let _ = app.music.navigate(Target::RecentlyAdded, "Recent".into());
    let generation = app.music.generation;
    app.music.apply(generation, Ok((items.clone(), None)));
    let show = |app: &mut App, source, width: u16| {
        app.source = source;
        screen(app, width, 30).join("\n")
    };
    let find_row = |text: &str, title: &str| -> String {
        text.lines()
            .find(|line| line.contains(title))
            .unwrap()
            .to_owned()
    };
    // Column is the default.
    assert_eq!(app.source, Source::Column);
    let text = show(&mut app, Source::Column, 120);
    assert!(text.contains("Source"), "{text}");
    assert!(find_row(&text, "Song 0").contains("Plex +1"), "{text}");
    assert!(text.contains("─ Spotify ─"), "{text}");
    // Too narrow for names falls back to two-letter codes.
    let text = show(&mut app, Source::Column, 80);
    assert!(find_row(&text, "Song 0").contains("PX+"), "{text}");
    let text = show(&mut app, Source::Code, 120);
    assert!(find_row(&text, "Song 0").contains("PX+"), "{text}");
    assert!(find_row(&text, "Song 1").contains("SU "), "{text}");
    assert!(text.contains("╰─ Plex, Spotify ─"), "{text}");
    let text = show(&mut app, Source::Off, 120);
    assert!(!text.contains("PX+") && !text.contains("Plex") && !text.contains("Spotify"));

    // The queue and the search results say it too.
    let track_view = |media: &Media| TrackView {
        id: media.id.clone(),
        title: media.title.clone(),
        artist: "Somebody".into(),
        media: Some(media.clone()),
        ..Default::default()
    };
    app.queue = items.iter().map(track_view).collect();
    app.results = app.queue.clone();
    for pane in [Focus::Queue, Focus::Search] {
        (app.focus, app.content) = (pane, pane);
        let text = show(&mut app, Source::Code, 120);
        assert!(find_row(&text, "Song 0").contains("PX+"), "{text}");
        assert!(text.contains(" Plex, Spotify "), "{text}");
        let text = show(&mut app, Source::Column, 120);
        assert!(find_row(&text, "Song 1").contains("Subsonic"), "{text}");
    }
}

#[test]
fn the_seek_bar_follows_its_setting_in_both_layouts() {
    use ma_tui::config::Spectrum;
    let mut app = app();
    (app.elapsed, app.duration) = (50.0, 200.0);
    for (braille, spectrum, played, rest) in [
        (false, Spectrum::Braille, '━', '─'),
        (true, Spectrum::Blocks, '⣿', '⣉'),
        (true, Spectrum::Off, '⣿', '⣉'),
    ] {
        app.layout = Layout::Panes;
        app.braille_seek_bar = braille;
        app.spectrum_style = spectrum;
        let rows = screen(&mut app, 120, 30);
        let line = &rows[row(&rows, "(-")];
        let count = |symbol| line.chars().filter(|c| *c == symbol).count();
        let (played, rest) = (count(played), count(rest));
        assert!(played > 10 && (played * 3).abs_diff(rest) <= 4, "{line}");
    }

    app.layout = Layout::Classic;
    app.braille_seek_bar = false;
    let plain = screen(&mut app, 120, 30).concat();
    assert!(!plain.contains('⣿') && !plain.contains('⣉'));

    app.braille_seek_bar = true;
    let rows = screen(&mut app, 120, 30);
    let line = &rows[row(&rows, "▶ PLAYING")];
    let count = |symbol| line.chars().filter(|c| *c == symbol).count();
    let (played, rest) = (count('⣿'), count('⣉'));
    assert!(played > 10 && (played * 3).abs_diff(rest) <= 4, "{line}");
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, KeyCode::Char(c));
    }
}

#[test]
fn a_filter_narrows_the_open_page_without_changing_what_acts_on_it() {
    let mut app = app();
    let mut items: Vec<_> = (0..30).map(track).collect();
    items[12].title = "Déjà Vu".into();
    items[20].title = "Deja again".into();
    open(&mut app, items);
    app.focus = Focus::Music;
    screen(&mut app, 120, 30);
    app.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
    assert!(app.narrowing, "Ctrl-F starts filtering");
    typed(&mut app, "deja");
    let rows = screen(&mut app, 120, 30);
    let text = rows.concat();
    assert!(
        text.contains("2 of 30") && text.contains("Filter: deja▏ ✕"),
        "{}",
        rows.join("\n")
    );
    assert!(text.contains("Déjà Vu") && text.contains("Deja again") && !text.contains("Song 1 "));
    // Its number is still that of its place in the whole.
    assert!(rows[row(&rows, "Déjà Vu")].contains("13"));

    // The cursor is on what is shown, also while typing, and never between.
    assert_eq!(app.music.page.cursor, 12);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.music.page.cursor, 20);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.music.page.cursor, 20);
    press(&mut app, KeyCode::Home);
    assert_eq!(app.music.page.cursor, 12);

    // Enter keeps it and gives the keys back, which act on the row shown.
    assert!(press(&mut app, KeyCode::Enter) == Action::None && !app.narrowing);
    press(&mut app, KeyCode::Char('x'));
    assert!(app
        .music
        .page
        .selected
        .contains(&app.music.page.items[12].uri));
    // Another page has its own, and the way back leads to this one.
    let _ = app.music.navigate(Target::RecentlyAdded, "Other".into());
    assert!(app.filter(Focus::Music).is_empty());
    app.music.back();
    assert_eq!(app.filter(Focus::Music), "deja");

    // Esc clears the filter first and only then leaves the page.
    let depth = app.music.history.len();
    press(&mut app, KeyCode::Esc);
    assert!(app.filter(Focus::Music).is_empty() && app.music.history.len() == depth);
    assert_eq!(app.music.page.cursor, 12);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.music.history.len(), depth - 1);
}

#[test]
fn a_filtered_queue_removes_the_item_shown_and_nothing_where_none_is() {
    let mut app = app();
    app.connected = true;
    app.queue_id = "queue".into();
    app.queue = (0..40)
        .map(|n| TrackView {
            id: format!("id{n}"),
            title: format!("Title {n}"),
            artist: if n % 10 == 7 { "Björk" } else { "Other" }.into(),
            ..Default::default()
        })
        .collect();
    app.focus = Focus::Queue;
    press(&mut app, KeyCode::F(5));
    app.paste("bjork title");
    press(&mut app, KeyCode::Enter);
    let rows = screen(&mut app, 120, 30);
    assert!(
        rows.concat().contains("Queue · 4 of 40"),
        "{}",
        rows.join("\n")
    );
    press(&mut app, KeyCode::Down);
    assert_eq!(app.queue_cursor, 17);
    let removes = |action, id: &str| {
        matches!(action, Action::Command(ma_tui::controls::Command::Queue { name: "delete_item", args, .. })
            if args == json!({"item_id_or_index": id}))
    };
    assert!(removes(press(&mut app, KeyCode::Delete), "id17"));
    // The server answers with a queue that lacks it.
    app.queue.remove(17);
    screen(&mut app, 120, 30);
    assert_eq!(app.queue[app.queue_cursor].id, "id27");

    // Nothing left to act on: the hidden row under the cursor is safe.
    press(&mut app, KeyCode::F(5));
    typed(&mut app, "zzz");
    press(&mut app, KeyCode::Enter);
    row(&screen(&mut app, 120, 30), "Nothing matches the filter");
    for code in [
        KeyCode::Delete,
        KeyCode::Enter,
        KeyCode::Char('J'),
        KeyCode::Char('P'),
    ] {
        assert!(press(&mut app, code) == Action::None);
        assert!(app.menu.is_none());
    }
    press(&mut app, KeyCode::Esc);
    assert!(removes(press(&mut app, KeyCode::Delete), "id27"));
}

#[test]
fn a_filter_narrows_the_search_results() {
    let mut app = app();
    let result = |kind: &str, name: &str| TrackView {
        title: name.into(),
        media: Some(Media::parse(
            &json!({"name": name, "item_id": name, "provider": "library",
                "uri": format!("library://{kind}/{name}")}),
            kind,
        )),
        ..Default::default()
    };
    app.results = vec![
        result("track", "Red"),
        result("track", "Blue"),
        result("artist", "Green"),
        result("album", "Dark blue"),
    ];
    (app.focus, app.content) = (Focus::Search, Focus::Search);
    press(&mut app, KeyCode::F(5));
    typed(&mut app, "blue");
    let text = screen(&mut app, 120, 30).concat();
    assert!(
        text.contains("Tracks · 1 of 2") && text.contains("Albums · 1 of 1"),
        "{text}"
    );
    assert!(!text.contains("Red") && !text.contains("Green"));
    assert_eq!(app.search_cursor, 1);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.search_cursor, 3);
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.search_cursor, 1);
    press(&mut app, KeyCode::F(5));
    typed(&mut app, "x");
    row(&screen(&mut app, 120, 30), "Nothing matches the filter");
    press(&mut app, KeyCode::Esc);
    let text = screen(&mut app, 120, 30).concat();
    assert!(
        text.contains("Tracks · 2")
            && text.contains("Artists · 1")
            && text.contains("Albums · 1")
            && text.contains("Green"),
        "{text}"
    );
}

#[test]
fn a_filter_is_drawn_at_every_size() {
    for (width, height) in [(20, 8), (50, 16), (80, 24), (110, 30), (150, 20), (280, 70)] {
        let mut app = app();
        open(&mut app, (0..9).map(track).collect());
        for focus in [Focus::Music, Focus::Queue] {
            app.focus = focus;
            press(&mut app, KeyCode::F(5));
            typed(
                &mut app,
                "a long filter that is wider than most of the panes ééé 世界",
            );
            screen(&mut app, width, height);
            press(&mut app, KeyCode::Enter);
            screen(&mut app, width, height);
        }
    }
}
