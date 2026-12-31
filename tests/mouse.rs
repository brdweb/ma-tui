//! Clicks and the wheel, aimed at what the last frame drew. All names invented.
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ma_tui::{
    config::Layout,
    controls::Command,
    mouse,
    music::{Media, Target},
    ui::{self, Action, App, Focus, PlayerView, TrackView},
};
use serde_json::json;

fn app(layout: Layout) -> App {
    let player = |id: &str| PlayerView {
        id: id.into(),
        name: format!("Speaker {id}"),
        available: true,
        state: "playing".into(),
        volume: Some(20),
        ..Default::default()
    };
    App {
        layout,
        connected: true,
        focus: Focus::Music,
        selected_id: Some("one".into()),
        players: vec![player("one"), player("two")],
        title: "Now this".into(),
        elapsed: 10.0,
        duration: 200.0,
        queue_id: "queue".into(),
        queue: (0..60)
            .map(|index| TrackView {
                id: format!("id{index}"),
                title: format!("Queued {index:02}"),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn screen(app: &mut App) -> Vec<String> {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 34)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    let cells = &terminal.backend().buffer().content;
    cells
        .chunks(120)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect()
}

/// Draw, then send `kind` to the first cell of `text`.
fn send(app: &mut App, text: &str, kind: MouseEventKind) -> Option<Action> {
    let rows = screen(app);
    let (row, column) = rows
        .iter()
        .enumerate()
        .find_map(|(row, line)| {
            let byte = line.find(text)?;
            Some((row, line[..byte].chars().count()))
        })
        .unwrap_or_else(|| panic!("{text} is not on screen:\n{}", rows.join("\n")));
    at(app, column as u16, row as u16, kind)
}

fn at(app: &mut App, column: u16, row: u16, kind: MouseEventKind) -> Option<Action> {
    let modifiers = KeyModifiers::NONE;
    mouse::event(
        app,
        MouseEvent {
            kind,
            column,
            row,
            modifiers,
        },
    )
}

const CLICK: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
const RIGHT: MouseEventKind = MouseEventKind::Down(MouseButton::Right);

fn plays(action: Option<Action>, item: &str) -> bool {
    matches!(action, Some(Action::Command(Command::Queue { name: "play_index", args, .. }))
        if args["index"] == item)
}

#[test]
fn a_click_selects_and_the_next_one_opens() {
    for layout in [Layout::Classic, Layout::Panes] {
        let mut app = app(layout);
        assert!(send(&mut app, "Queued 03", CLICK) == Some(Action::None));
        assert!(app.focus == Focus::Queue);
        assert_eq!(app.queue_cursor, 3);
        assert!(plays(send(&mut app, "Queued 03", CLICK), "id3"));
        // Another row is only selected.
        assert!(send(&mut app, "Queued 01", CLICK) == Some(Action::None));
        assert_eq!(app.queue_cursor, 1);
    }
}

/// A list that scrolled to its cursor afresh on every frame would move under
/// the pointer, so a second click would land on another row.
#[test]
fn a_click_in_a_scrolled_list_does_not_move_the_list() {
    for layout in [Layout::Classic, Layout::Panes] {
        let mut app = app(layout);
        app.focus = Focus::Queue;
        app.queue_cursor = 40;
        let before = screen(&mut app);
        let line = |rows: &[String]| rows.iter().position(|row| row.contains("Queued 39"));
        send(&mut app, "Queued 39", CLICK);
        assert_eq!(app.queue_cursor, 39);
        assert_eq!(line(&screen(&mut app)), line(&before));
        assert!(plays(send(&mut app, "Queued 39", CLICK), "id39"));
    }
}

#[test]
fn the_wheel_moves_the_list_under_the_pointer_without_taking_the_keys() {
    let mut app = app(Layout::Panes);
    send(&mut app, "Queued 03", MouseEventKind::ScrollDown);
    assert_eq!(app.queue_cursor, 3);
    assert!(app.focus == Focus::Music);
    send(&mut app, "Queued 03", MouseEventKind::ScrollUp);
    send(&mut app, "Queued 03", MouseEventKind::ScrollUp);
    assert_eq!(app.queue_cursor, 0);
    assert!(send(&mut app, "Queued 03", MouseEventKind::Moved).is_none());
}

#[test]
fn one_click_in_the_sidebar_goes_there() {
    let mut app = app(Layout::Panes);
    let opened = send(&mut app, "Recently added", CLICK);
    assert!(
        matches!(opened, Some(Action::Browse { target, .. }) if target == Target::RecentlyAdded)
    );
    // From inside a page it replaces the path rather than adding to it.
    let opened = send(&mut app, "Recently played", CLICK);
    assert!(
        matches!(opened, Some(Action::Browse { target, .. }) if target == Target::RecentlyPlayed)
    );
    assert_eq!(app.music.history.len(), 1);

    let chosen = send(&mut app, "Speaker two", CLICK);
    assert!(matches!(chosen, Some(Action::Select(id)) if id == "two"));
}

#[test]
fn the_player_seeks_pauses_and_changes_volume() {
    for layout in [Layout::Classic, Layout::Panes] {
        for braille in [false, true] {
            let mut app = app(layout);
            app.braille_seek_bar = braille;
            let rows = screen(&mut app);
            let volume = send(&mut app, "Now this", MouseEventKind::ScrollUp);
            assert!(matches!(
                volume,
                Some(Action::Command(Command::Player {
                    name: "volume_up",
                    ..
                }))
            ));
            let label = if layout == Layout::Panes {
                "▶ Now this"
            } else {
                "▶ PLAYING"
            };
            assert!(send(&mut app, label, CLICK) == Some(Action::Toggle));

            // The middle of the bar is the middle of the track.
            let (row, start, width) = if layout == Layout::Panes {
                let row = rows.iter().position(|row| row.contains("(-")).unwrap();
                let bar = |c: &char| matches!(c, '━' | '─' | '⣿' | '⣉');
                let start = rows[row].chars().position(|c| bar(&c)).unwrap();
                (row, start, rows[row].chars().filter(bar).count())
            } else {
                let row = rows
                    .iter()
                    .position(|row| row.contains("▶ PLAYING"))
                    .unwrap();
                (row, 12, 120 - 24)
            };
            let middle = (start + width / 2) as u16;
            let Some(Action::Seek(position)) = at(&mut app, middle, row as u16, CLICK) else {
                panic!("a click on the bar seeks");
            };
            assert!((position - 100.0).abs() < 2.0, "{position}");

            app.players[0].available = false;
            screen(&mut app);
            assert!(at(&mut app, middle, row as u16, CLICK).is_none());
        }
    }
}

#[test]
fn the_labels_of_the_play_bar_are_buttons() {
    let mut app = app(Layout::Panes);
    for (label, command) in [("Shuffle: Off", "shuffle"), ("Repeat: Off", "repeat")] {
        let action = send(&mut app, label, CLICK);
        assert!(
            matches!(action, Some(Action::Command(Command::Queue { name, .. })) if name == command)
        );
    }
    send(&mut app, "Type ?", CLICK);
    assert!(app.menu.is_some());
}

#[test]
fn a_menu_takes_the_click_and_one_outside_only_closes_it() {
    let mut app = app(Layout::Panes);
    app.menu = Some(ma_tui::controls::Menu::new(&app));
    // Typed text is safe from the wheel, and the volume from a stray turn.
    assert!(send(&mut app, "Now this", MouseEventKind::ScrollUp).is_none());
    assert!(send(&mut app, "Playback", CLICK).is_none(), "a heading");
    let chosen = send(&mut app, "Next track", CLICK);
    app.menu = Some(ma_tui::controls::Menu::new(&app));
    let menu = app.menu.as_ref().unwrap();
    let next = menu
        .entries
        .iter()
        .find(|entry| entry.label == "Next track");
    assert!(chosen == next.map(|entry| entry.action.clone()));
    app.menu = None;
    send(&mut app, "Type ?", CLICK);
    send(&mut app, "Next track", CLICK);
    assert!(app.menu.is_none());

    app.menu = Some(ma_tui::controls::Menu::new(&app));
    assert!(send(&mut app, "Speaker two", CLICK) == Some(Action::None));
    assert!(app.menu.is_none());
    assert_eq!(app.selected_id.as_deref(), Some("one"));
}

#[test]
fn a_right_click_opens_the_playback_menu_of_that_item() {
    let mut app = app(Layout::Panes);
    send(&mut app, "Recently added", CLICK);
    let items = (0..5)
        .map(|index| {
            Media::parse(
                &json!({"name": format!("Song {index}"), "uri": format!("library://track/{index}")}),
                "track",
            )
        })
        .collect();
    let generation = app.music.generation;
    app.music.apply(generation, Ok((items, None)));
    send(&mut app, "Song 3", RIGHT);
    assert_eq!(app.music.page.cursor, 3);
    assert!(app
        .menu
        .as_ref()
        .is_some_and(|menu| menu.title.contains("Song 3")));
}

#[test]
fn clicking_the_search_field_starts_a_search_and_never_clears_one() {
    let mut app = app(Layout::Panes);
    send(&mut app, "Type /", CLICK);
    assert!(app.editing);
    app.query = "abba".into();
    assert!(send(&mut app, "abba", CLICK).is_none());
    assert_eq!(app.query, "abba");
    send(&mut app, "Speaker one", CLICK);
    assert!(!app.editing);
}

#[test]
fn reopening_a_menu_shows_its_first_section_heading() {
    let mut app = app(Layout::Panes);
    // Scroll down in a menu in a short terminal so Pane::Menu records a non-zero offset.
    let mut menu = ma_tui::controls::Menu::new(&app);
    menu.cursor = menu.entries.len() - 1;
    app.menu = Some(menu);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 18)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &mut app)).unwrap();

    // Open a fresh menu at cursor 0; the top section heading must not be scrolled off.
    app.menu = Some(ma_tui::controls::Menu::new(&app));
    terminal.draw(|frame| ui::draw(frame, &mut app)).unwrap();
    let cells = &terminal.backend().buffer().content;
    let rendered: String = cells.iter().map(|cell| cell.symbol()).collect();
    assert!(
        rendered.contains("Playback"),
        "first section heading was hidden by stale menu scroll offset"
    );
}

#[test]
fn choosing_a_player_leaves_the_rest_of_the_screen_alone() {
    use crossterm::event::{KeyCode, KeyEvent};
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE));
    let mut app = app(Layout::Panes);
    let _ = app.music.navigate(Target::RecentlyAdded, "Recent".into());
    app.results = vec![TrackView {
        title: "Found".into(),
        ..Default::default()
    }];
    let choose = |app: &mut App, name: &str| {
        let action = send(app, name, CLICK);
        assert!(matches!(action, Some(Action::Select(_))));
        // As when the server has answered, until when the old queue is shown.
        app.leaving = None;
        app.queue = vec![TrackView {
            title: "Its queue".into(),
            ..Default::default()
        }];
        screen(app).join("\n")
    };
    // An open page, then search results, stay where they are.
    let shown = choose(&mut app, "Speaker two");
    assert!(shown.contains("Recent ") && !shown.contains("Its queue"));
    assert!(app.focus == Focus::Music);
    (app.focus, app.content) = (Focus::Search, Focus::Search);
    let shown = choose(&mut app, "Speaker one");
    assert!(shown.contains("Found") && !shown.contains("Its queue"));
    assert!(app.focus == Focus::Search);

    // The queue stays too, and then shows that of the new player.
    app.focus = Focus::Queue;
    let shown = choose(&mut app, "Speaker two");
    assert!(shown.contains("Its queue") && !shown.contains("Found"));
    assert!(app.focus == Focus::Queue);

    // Clicking the Players pane while on the queue keeps the queue on screen.
    send(&mut app, "Players", CLICK);
    assert!(app.focus == Focus::Players && app.showing_queue());
    assert!(screen(&mut app).join("\n").contains("Its queue"));
    press(&mut app, KeyCode::Esc);
    assert!(app.focus == Focus::Queue);

    // At home with no search results, Tab goes straight from Queue to Players
    // and keeps the queue visible too.
    app.music.home();
    app.results.clear();
    (app.focus, app.content) = (Focus::Queue, Focus::Music);
    press(&mut app, KeyCode::Tab);
    assert!(app.focus == Focus::Players && app.showing_queue());
    assert!(screen(&mut app).join("\n").contains("Its queue"));
    press(&mut app, KeyCode::Esc);
    assert!(app.focus == Focus::Queue);
}

#[test]
fn a_right_click_in_the_queue_opens_that_items_menu() {
    for layout in [Layout::Classic, Layout::Panes] {
        let mut app = app(layout);
        if layout == Layout::Panes {
            app.focus = Focus::Queue;
            app.content = Focus::Queue;
        }
        for (index, item) in app.queue.iter_mut().enumerate() {
            item.media = Some(Media::parse(
                &json!({"name": item.title, "item_id": index.to_string(), "provider": "library",
                    "uri": format!("library://track/{index}")}),
                "track",
            ));
        }
        let labels = |app: &App| -> Vec<String> {
            let menu = app.menu.as_ref().unwrap();
            menu.entries.iter().map(|e| e.label.clone()).collect()
        };
        assert!(send(&mut app, "Queued 02", RIGHT) == Some(Action::None));
        assert_eq!(app.queue_cursor, 2);
        assert_eq!(
            labels(&app),
            [
                "Play now",
                "Move up",
                "Move down",
                "Remove from queue",
                "Start radio (replace queue)",
                "Add to favourites",
                "Add to playlist…",
                "Lyrics",
            ]
        );
        let command = |name, args| {
            Some(Action::Command(Command::Queue {
                id: "queue".into(),
                name,
                args,
            }))
        };
        assert!(
            send(&mut app, "Remove from queue", CLICK)
                == command("delete_item", json!({"item_id_or_index": "id2"}))
        );
        assert!(app.menu.is_none());
        send(&mut app, "Queued 02", RIGHT);
        assert!(
            send(&mut app, "Move down", CLICK)
                == command("move_item", json!({"queue_item_id": "id2", "pos_shift": 1}))
        );
        // The first item cannot go up.
        send(&mut app, "Queued 00", RIGHT);
        assert!(!labels(&app).contains(&"Move up".into()));
        app.menu = None;
        // Without a speaker only the library and reading entries are left.
        app.players.clear();
        send(&mut app, "Queued 00", RIGHT);
        assert_eq!(labels(&app)[0], "Add to favourites");
    }
}

#[test]
fn a_track_leads_to_its_album_and_artists_from_every_menu() {
    use crossterm::event::{KeyCode, KeyEvent};
    let details = json!({
        "name": "Song", "item_id": "1", "provider": "library", "uri": "library://track/1",
        "album": {"name": "The Album", "item_id": "7", "provider": "library",
            "uri": "library://album/7"},
        "artists": [
            {"name": "First", "item_id": "8", "provider": "library", "uri": "library://artist/8"},
            {"name": "Second", "item_id": "9", "provider": "spotify", "uri": "spotify://artist/9"},
            // Without an identity there is nothing to open.
            {"name": "Unknown"},
        ],
    });
    let links = |app: &App| -> Vec<String> {
        let menu = app.menu.as_ref().unwrap();
        let links = menu.entries.iter().filter(|e| e.section == "Go to");
        links.map(|e| e.label.clone()).collect()
    };
    let all = [
        "Go to album: The Album",
        "Go to artist: First",
        "Go to artist: Second",
    ];
    for layout in [Layout::Classic, Layout::Panes] {
        let mut app = app(layout);
        app.queue_details = json!({"current_item": {"media_item": details}});
        app.queue[2].media = Some(Media::parse(&details, "track"));
        app.focus = Focus::Queue;

        // From the queue, onto a page that knows what to play from.
        send(&mut app, "Queued 02", RIGHT);
        assert_eq!(links(&app), all);
        let action = send(&mut app, "Go to album: The Album", CLICK);
        let album = Target::Album {
            id: "7".into(),
            provider: "library".into(),
        };
        assert!(
            matches!(action, Some(Action::Browse { target, .. }) if target == album),
            "the album opens"
        );
        assert!(app.menu.is_none() && app.focus == Focus::Music && app.content == Focus::Music);
        assert_eq!(app.music.page.title, "The Album");
        assert_eq!(app.music.page.uri, "library://album/7");

        // There, its tracks do not lead to where one already is.
        let generation = app.music.generation;
        let items = vec![Media::parse(&details, "track")];
        app.music.apply(generation, Ok((items, None)));
        app.key(KeyEvent::new(KeyCode::Char('P'), KeyModifiers::NONE));
        assert_eq!(links(&app), all[1..]);
        app.menu = None;

        // The player and its controls lead there without a speaker, too.
        app.focus = Focus::Queue;
        send(&mut app, "Now this", RIGHT);
        assert_eq!(links(&app), all);
        app.selected_id = None;
        let action = send(&mut app, "Go to artist: Second", CLICK);
        assert!(matches!(
            action,
            Some(Action::Browse {
                target: Target::Artist { .. },
                ..
            })
        ));
        app.selected_id = Some(app.players[0].id.clone());
        app.focus = Focus::Queue;
        app.key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(links(&app), all);
        app.menu = None;

        // Going back leads through the pages.
        app.music.back();
        assert_eq!(app.music.page.title, "The Album");

        // Nothing playing, nothing to show.
        app.queue_details = json!({});
        send(&mut app, "Now this", RIGHT);
        assert!(app.menu.is_none());
    }
}

fn found(app: &mut App) {
    app.results = ["track", "album", "artist"]
        .into_iter()
        .flat_map(|kind| {
            (0..2).map(move |index| {
                let title = format!("{kind} {index:02}");
                let uri = format!("library://{kind}/{index}");
                let media = Media::parse(
                    &json!({"name": title, "item_id": index.to_string(),
                        "provider": "library", "uri": uri}),
                    kind,
                );
                TrackView {
                    title,
                    uri,
                    media: Some(media),
                    ..Default::default()
                }
            })
        })
        .collect();
    app.focus = Focus::Search;
    app.content = Focus::Search;
    app.search_cursor = 0;
}

#[test]
fn a_double_click_and_enter_do_what_is_configured() {
    use crossterm::event::{KeyCode, KeyEvent};
    use ma_tui::config::TrackAction;
    let mut app = app(Layout::Panes);
    let track = |index: usize| {
        Media::parse(
            &json!({"name": format!("Song {index}"), "item_id": index.to_string(),
                "provider": "library", "uri": format!("library://track/{index}")}),
            "track",
        )
    };
    let album = Media::parse(
        &json!({"name": "Album", "item_id": "7", "provider": "library",
            "uri": "library://album/7"}),
        "album",
    );
    let _ = app.music.open(album.open.clone().unwrap(), &album);
    let generation = app.music.generation;
    app.music
        .apply(generation, Ok(((0..4).map(track).collect(), None)));
    let enter = |app: &mut App| app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let uri = || String::from("library://track/2");
    for (configured, expected) in [
        (TrackAction::Play, Action::Play(uri())),
        (
            TrackAction::PlayFromHere,
            Action::PlayFrom {
                collection: "library://album/7".into(),
                start: uri(),
            },
        ),
        (TrackAction::PlayNext, Action::PlayNext(uri())),
        (TrackAction::AddToQueue, Action::Enqueue(uri())),
    ] {
        app.track_action = configured;
        app.mouse.clicked = None;
        assert!(send(&mut app, "Song 2", CLICK) == Some(Action::None));
        assert!(send(&mut app, "Song 2", CLICK) == Some(expected.clone()));
        // The third click of a triple-click does not do it again.
        assert!(send(&mut app, "Song 2", CLICK) == Some(Action::None));
        // Nor does a click on the selected row some time later.
        let (_, _, at) = app.mouse.clicked.as_mut().unwrap();
        *at -= std::time::Duration::from_secs(1);
        assert!(send(&mut app, "Song 2", CLICK) == Some(Action::None));
        assert!(enter(&mut app) == expected);
        assert!(app.menu.is_none());
    }
    // The menu stays one step away.
    send(&mut app, "Song 2", RIGHT);
    assert!(app.menu.take().is_some());

    // Outside an album or playlist nothing says what comes next.
    app.track_action = TrackAction::PlayFromHere;
    found(&mut app);
    assert!(enter(&mut app) == Action::Play("library://track/0".into()));
    app.players.clear();
    assert!(enter(&mut app) == Action::None);
    assert_eq!(app.status, "Select an available speaker first");
}

#[test]
fn a_right_click_opens_the_menu_whatever_a_double_click_does() {
    use ma_tui::config::TrackAction;
    for (layout, rows) in [
        (Layout::Classic, &["track 01", "album 01", "artist 01"][..]),
        (Layout::Panes, &["track 01", "album 01", "artist 01"][..]),
    ] {
        for configured in [TrackAction::Menu, TrackAction::PlayFromHere] {
            let mut app = app(layout);
            app.track_action = configured;
            found(&mut app);
            for row in rows {
                assert!(send(&mut app, row, RIGHT) == Some(Action::None));
                assert!(app.menu.take().is_some(), "{row}");
            }
        }
    }
}

#[test]
fn q_asks_first_where_that_is_configured() {
    use crossterm::event::{KeyCode, KeyEvent};
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE));
    let q = KeyCode::Char('q');
    for layout in [Layout::Classic, Layout::Panes] {
        let mut app = app(layout);
        assert!(press(&mut app, q) == Action::Quit);
        app.confirm_quit = true;
        // It must be possible to leave without a server.
        app.connected = false;
        for (answer, quits) in [
            (KeyCode::Char('y'), true),
            (KeyCode::Enter, true),
            (KeyCode::Char('n'), false),
            (KeyCode::Esc, false),
            (q, false),
        ] {
            app.menu = None;
            assert!(press(&mut app, q) == Action::None && app.menu.is_some());
            assert!(screen(&mut app).concat().contains("Quit (y)"));
            assert!((press(&mut app, answer) == Action::Quit) == quits);
            assert!(quits || app.menu.is_none());
        }
        press(&mut app, q);
        assert!(send(&mut app, "Stay (n)", CLICK) == Some(Action::None) && app.menu.is_none());
        press(&mut app, q);
        assert!(send(&mut app, "Quit (y)", CLICK) == Some(Action::Quit));
        app.menu = None;

        // Only music that plays here ends with it.
        let warns = |app: &mut App| {
            press(app, q);
            let label = app.menu.take().unwrap().entries[0].label.clone();
            label.contains("stops the music")
        };
        app.players[0].state = "playing".into();
        assert!(!warns(&mut app));
        app.local_endpoint = Some(app.players[0].id.clone());
        assert!(warns(&mut app));
        app.players[0].state = "paused".into();
        assert!(!warns(&mut app));

        // Ctrl-C does not ask, also while the question is there.
        press(&mut app, q);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(app.key(ctrl_c) == Action::Quit);
    }
}

#[test]
fn back_leaves_one_level_at_a_time() {
    let mut app = app(Layout::Panes);
    send(&mut app, "Recently added", CLICK);
    let _ = app.music.navigate(Target::InProgress, "Deeper".into());
    app.focus = Focus::Players;
    send(&mut app, "‹ Back", CLICK);
    assert!(app.music.page.target == Target::RecentlyAdded);
    assert!(app.focus == Focus::Music);

    // The queue and the results only cover the page.
    app.focus = Focus::Queue;
    send(&mut app, "‹ Back", CLICK);
    app.focus = Focus::Search;
    app.content = Focus::Search;
    send(&mut app, "‹ Back", CLICK);
    assert!(app.focus == Focus::Music && app.content == Focus::Music);
    assert!(app.music.page.target == Target::RecentlyAdded);

    // So does a menu, and a prompt leads back to its menu.
    app.menu = Some(ma_tui::controls::Menu::new(&app));
    send(&mut app, "Set volume (0", CLICK);
    assert!(app.menu.as_ref().is_some_and(|menu| menu.prompt.is_some()));
    send(&mut app, "‹ Back", CLICK);
    assert!(app.menu.as_ref().is_some_and(|menu| menu.prompt.is_none()));
    send(&mut app, "‹ Back", CLICK);
    assert!(app.menu.is_none());
    assert!(app.music.page.target == Target::RecentlyAdded);

    send(&mut app, "‹ Back", CLICK);
    assert!(app.music.page.target == Target::Home);
    assert!(!screen(&mut app).concat().contains("‹ Back"));
}

#[test]
fn the_queue_box_shows_the_queue_and_returns() {
    let mut app = app(Layout::Panes);
    send(&mut app, "Recently added", CLICK);
    for content in [Focus::Music, Focus::Search] {
        app.focus = content;
        app.content = content;
        assert!(!screen(&mut app).concat().contains("Queued 03"));
        send(&mut app, " Queue ", CLICK);
        assert!(screen(&mut app).concat().contains("Queued 03"));
        send(&mut app, " Queue ", CLICK);
        assert!(app.focus == content && app.content == content);
        assert!(app.music.page.target == Target::RecentlyAdded);
    }
}

#[test]
fn the_player_has_buttons_that_leave_room_for_a_message() {
    for layout in [Layout::Classic, Layout::Panes] {
        let mut app = app(layout);
        app.mouse.enabled = true;
        assert!(!screen(&mut app).concat().contains("[Prev]"));
        app.player_buttons = true;
        app.status = "Connected".into();
        app.artist = "Some artist".into();
        app.queue_details = json!({"current_item": {"media_item": {
            "uri": "library://track/5", "item_id": "5", "provider": "library",
            "media_type": "track", "name": "Now this", "favorite": false
        }}});
        let mut click = |label: &str| send(&mut app, label, CLICK).unwrap();
        assert!(click("[Prev]") == Action::Previous);
        assert!(click("[Play/Pause]") == Action::Toggle);
        assert!(click("[Next]") == Action::Next);
        for (label, command) in [("[Shuffle]", "shuffle"), ("[Repeat]", "repeat")] {
            assert!(matches!(click(label),
                Action::Command(Command::Queue { name, .. }) if name == command));
        }
        assert!(matches!(
            click("[Like]"),
            Action::Favorite { favorite: true, .. }
        ));
        for (label, command) in [("[Vol-]", "volume_down"), ("[Vol+]", "volume_up")] {
            assert!(matches!(click(label),
                Action::Command(Command::Player { name, .. }) if name == command));
        }
        let text = screen(&mut app).concat();
        assert!(text.contains("Connected") && text.contains("Some artist"));

        // A long message is shown whole, and the buttons stay where they are.
        let place = |rows: Vec<String>| rows.iter().position(|row| row.contains("[Prev]"));
        let before = place(screen(&mut app));
        app.status = "Command failed (not retried): the server took too long to answer".into();
        let rows = screen(&mut app);
        assert!(rows.concat().contains(&app.status));
        assert_eq!(place(rows), before);

        app.player_buttons = false;
        assert!(!screen(&mut app).concat().contains("[Prev]"));
    }
}

#[test]
fn the_filter_label_starts_and_clears_a_filter_and_clicks_hit_what_is_shown() {
    let mut app = app(Layout::Panes);
    app.focus = Focus::Queue;
    send(&mut app, "F5 Filter", CLICK);
    assert!(app.narrowing);
    app.paste("1");
    let all = app.queue.len();
    let left = app.visible(Focus::Queue);
    assert!(!left.is_empty() && left.len() < all);
    // A click ends typing and selects the row under it.
    let target = left[1];
    let title = app.queue[target].title.clone();
    send(&mut app, &title, CLICK);
    assert!(!app.narrowing && app.queue_cursor == target);
    // The wheel goes by what is shown.
    send(&mut app, &title, MouseEventKind::ScrollDown);
    assert_eq!(app.queue_cursor, *left.get(4).or(left.last()).unwrap());
    send(&mut app, "Filter: 1", CLICK);
    assert!(app.filter(Focus::Queue).is_empty());

    // A library listing is filtered by the server, also when it is cleared.
    let target = |search: Option<&str>| Target::Library {
        kind: ma_tui::music::Kind::Tracks,
        offset: 0,
        favorite: false,
        search: search.map(Into::into),
        order: ma_tui::music::Order::Name,
    };
    let _ = app.music.navigate(target(None), "Tracks".into());
    let row =
        json!({"name": "One", "item_id": "1", "provider": "library", "uri": "library://track/1"});
    let generation = app.music.generation;
    app.music
        .apply(generation, Ok((vec![Media::parse(&row, "track")], None)));
    app.focus = Focus::Music;
    send(&mut app, "F5 Filter", CLICK);
    assert!(app.music.filtering && !app.narrowing);
    app.music.filtering = false;
    let _ = app.music.replace(target(Some("one")));
    let generation = app.music.generation;
    app.music
        .apply(generation, Ok((vec![Media::parse(&row, "track")], None)));
    let action = send(&mut app, "Filter ✕", CLICK);
    assert!(matches!(action, Some(Action::Browse { target: found, .. }) if found == target(None)));
}

#[test]
fn classic_supports_single_click_speaker_player_labels_shortcuts_back_and_filtered_lists() {
    let mut app = app(Layout::Classic);
    // Top bar shortcuts, shuffle/repeat labels, and track title toggle.
    for (label, command) in [("SHUFFLE OFF", "shuffle"), ("REPEAT OFF", "repeat")] {
        let action = send(&mut app, label, CLICK);
        assert!(
            matches!(action, Some(Action::Command(Command::Queue { name, .. })) if name == command),
            "{label}: {action:?}"
        );
    }
    assert!(send(&mut app, "Now this", CLICK) == Some(Action::Toggle));
    let rows = screen(&mut app);
    assert!(!rows[0].contains("/ Search"));
    let rule = rows.iter().rposition(|row| row.starts_with('─')).unwrap();
    assert!(
        rows[rule + 1].ends_with("/ Search · ? Help · F2 Settings"),
        "{}",
        rows[rule + 1]
    );
    send(&mut app, "/ Search", CLICK);
    assert!(app.editing);
    app.editing = false;
    send(&mut app, "? Help", CLICK);
    assert!(app.menu.is_some());
    assert!(send(&mut app, "Set volume (0", CLICK).is_some());
    assert!(app.menu.as_ref().is_some_and(|menu| menu.prompt.is_some()));
    send(&mut app, "‹ Back · SET VOLUME", CLICK);
    assert!(app.menu.as_ref().is_some_and(|menu| menu.prompt.is_none()));
    send(&mut app, "‹ Back", CLICK);
    assert!(app.menu.is_none());
    assert!(send(&mut app, "F2 Settings", CLICK) == Some(Action::OpenSettings));
    app.key_hints = false;
    let compact = screen(&mut app);
    assert!(compact
        .last()
        .unwrap()
        .ends_with("/ Search · ? Help · F2 Settings"));
    assert!(send(&mut app, "F2 Settings", CLICK) == Some(Action::OpenSettings));
    app.key_hints = true;

    // ‹ Back leaves search results and music pages.
    app.focus = Focus::Search;
    app.content = Focus::Search;
    send(&mut app, "‹ Back", CLICK);
    assert!(app.focus == Focus::Music && app.content == Focus::Music);

    let _ = app.music.navigate(Target::RecentlyAdded, "Recent".into());
    app.details = Some(ma_tui::details::Details {
        title: "Info".into(),
        ..Default::default()
    });
    send(&mut app, "‹ Back", CLICK);
    assert!(app.details.is_none());
    send(&mut app, "‹ Back", CLICK);
    assert!(app.music.page.target == Target::Home);

    // Filter label starts/clears filter, and clicks hit underlying indices in 2-row lists.
    app.focus = Focus::Queue;
    let rows = screen(&mut app);
    let (row, line) = rows
        .iter()
        .enumerate()
        .find(|(_, line)| line.contains("QUEUE · ") && line.contains("F5 Filter"))
        .expect("queue heading shows F5 Filter");
    let byte = line.find("F5 Filter").unwrap();
    at(
        &mut app,
        line[..byte].chars().count() as u16,
        row as u16,
        CLICK,
    );
    assert!(app.narrowing);
    app.paste("1");
    let left = app.visible(Focus::Queue);
    assert!(!left.is_empty() && left.len() < app.queue.len());
    let target = left[1];
    let title = app.queue[target].title.clone();
    send(&mut app, &title, CLICK);
    assert!(!app.narrowing && app.queue_cursor == target);
    send(&mut app, &title, MouseEventKind::ScrollDown);
    assert_eq!(app.queue_cursor, *left.get(4).or(left.last()).unwrap());
    send(&mut app, "Filter: 1", CLICK);
    assert!(app.filter(Focus::Queue).is_empty());

    // Single-click selects a speaker immediately.
    let chosen = send(&mut app, "Speaker two", CLICK);
    assert!(matches!(chosen, Some(Action::Select(id)) if id == "two"));
}

fn grouped_results(app: &mut App) {
    app.focus = Focus::Search;
    app.content = Focus::Search;
    app.results = [("track", 40), ("album", 3), ("artist", 30), ("podcast", 1)]
        .iter()
        .flat_map(|(kind, count)| (0..*count).map(move |index| (kind, index)))
        .map(|(kind, index)| TrackView {
            media: Some(Media::parse(
                &json!({"name": format!("{kind} {index:02}"), "item_id": index.to_string(),
                    "provider": "library", "uri": format!("library://{kind}/{index}")}),
                kind,
            )),
            title: format!("[{kind}] {index:02}"),
            artist: "Somebody".into(),
            ..Default::default()
        })
        .collect();
}

#[test]
fn each_kind_of_result_has_a_panel() {
    use crossterm::event::{KeyCode, KeyEvent};
    let mut app = app(Layout::Panes);
    grouped_results(&mut app);
    let press = |app: &mut App, code| app.key(KeyEvent::new(code, KeyModifiers::NONE));
    let rows = screen(&mut app);
    let text = rows.concat();
    for title in ["Tracks · 40", "Albums · 3", "Artists · 30", "Podcasts · 1"] {
        assert!(text.contains(title), "{title}:\n{}", rows.join("\n"));
    }
    assert!(text.contains("track 00 · Somebody") && !text.contains("[album]"));

    // The arrows stay in a panel, and Tab goes through them before it leaves.
    press(&mut app, KeyCode::End);
    assert_eq!(app.search_cursor, 39);
    press(&mut app, KeyCode::Down);
    assert_eq!(app.search_cursor, 39);
    for start in [40, 43, 73] {
        press(&mut app, KeyCode::Tab);
        assert_eq!(app.search_cursor, start);
        press(&mut app, KeyCode::Home);
        assert_eq!(app.search_cursor, start);
    }
    press(&mut app, KeyCode::BackTab);
    assert_eq!(app.search_cursor, 43);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert!(app.focus == Focus::Library);
    press(&mut app, KeyCode::Tab);
    assert!(app.focus == Focus::Players);

    // A click and the wheel act on the panel under the pointer.
    send(&mut app, "artist 01", CLICK);
    assert!(app.focus == Focus::Search);
    assert_eq!(app.search_cursor, 44);
    send(&mut app, "album 01", MouseEventKind::ScrollDown);
    assert_eq!(app.search_cursor, 42);
    send(&mut app, "artist 02", CLICK);
    send(&mut app, "artist 02", CLICK);
    assert!(app.focus == Focus::Music && app.music.page.title.contains("artist 02"));
}

#[test]
fn a_small_window_shows_one_panel_of_results() {
    use crossterm::event::{KeyCode, KeyEvent};
    let mut app = app(Layout::Panes);
    grouped_results(&mut app);
    let draw = |app: &mut App| {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 16)).unwrap();
        terminal.draw(|frame| ui::draw(frame, app)).unwrap();
        let cells = &terminal.backend().buffer().content;
        cells.iter().map(|cell| cell.symbol()).collect::<String>()
    };
    let text = draw(&mut app);
    assert!(text.contains("Tracks · 40 · 1 of 4") && !text.contains("Albums"));
    app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    let text = draw(&mut app);
    assert!(text.contains("Albums · 3 · 2 of 4") && text.contains("album 02"));
}
