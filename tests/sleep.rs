use ma_tui::{
    chapters::{Chapter, Chapters},
    controls::{Command, Menu},
    events::{translate, Event},
    ui::{self, Action, App, PlayerView},
};
use serde_json::{json, Value};

fn player(id: &str, details: Value) -> PlayerView {
    PlayerView {
        id: id.into(),
        name: format!("Speaker {id}"),
        available: true,
        state: "playing".into(),
        details,
        ..Default::default()
    }
}

fn app(details: Value) -> App {
    App {
        connected: true,
        selected_id: Some("one".into()),
        players: vec![player("one", details)],
        ..Default::default()
    }
}

fn shown(details: Value, now: f64) -> Option<String> {
    let mut app = app(details);
    app.count_down(now);
    app.sleep
}

#[test]
fn the_countdown_names_what_stops_playback_and_the_time_left() {
    for (details, expected) in [
        // 2.10.x: an expiry and no mode at all.
        (
            json!({"sleep_timer_expires_at": 1900.0}),
            Some("SLEEP 15:00"),
        ),
        (
            json!({"sleep_timer_mode":"duration","sleep_timer_expires_at": 1000.2}),
            Some("SLEEP 0:01"),
        ),
        (
            json!({"sleep_timer_mode":"end_of_item","sleep_timer_expires_at": 1200}),
            Some("SLEEP AT END OF ITEM 3:20"),
        ),
        (
            json!({"sleep_timer_mode":"end_of_chapter","sleep_timer_expires_at": 1200}),
            Some("SLEEP AT CHAPTER END 3:20"),
        ),
        // Paused: the server knows the point but not when it comes.
        (
            json!({"sleep_timer_mode":"end_of_item","sleep_timer_expires_at": null}),
            Some("SLEEP AT END OF ITEM"),
        ),
        // The estimate can pass before the stop does.
        (
            json!({"sleep_timer_mode":"end_of_chapter","sleep_timer_expires_at": 990}),
            Some("SLEEP AT CHAPTER END"),
        ),
        // A mode added later is still a running timer.
        (
            json!({"sleep_timer_mode":"at_sunrise","sleep_timer_expires_at": 1060}),
            Some("SLEEP TIMER 1:00"),
        ),
        // Run out, cancelled, never set, and malformed.
        (json!({"sleep_timer_expires_at": 1000.0}), None),
        (json!({"sleep_timer_expires_at": 12.0}), None),
        (
            json!({"sleep_timer_mode":null,"sleep_timer_expires_at":null}),
            None,
        ),
        (json!({}), None),
        (json!({"sleep_timer_expires_at":"soon"}), None),
    ] {
        assert_eq!(
            shown(details.clone(), 1000.0).as_deref(),
            expected,
            "{details}"
        );
    }
}

#[test]
fn only_a_visible_change_asks_for_a_new_frame() {
    let mut app = app(json!({"sleep_timer_expires_at": 1900.0}));
    assert!(app.count_down(1000.0));
    assert!(!app.count_down(1000.4), "the same second is already shown");
    assert!(app.count_down(1001.0));
    assert_eq!(app.sleep.as_deref(), Some("SLEEP 14:59"));
    assert!(app.count_down(2000.0), "it disappears when it has run out");
    assert_eq!(app.sleep, None);
    assert!(!app.count_down(2001.0));
}

#[test]
fn a_grouped_speaker_shows_its_leaders_timer() {
    let leader = json!({"sleep_timer_expires_at": 1900.0});
    for field in ["synced_to", "active_group"] {
        let mut app = app(json!({field: "two", "sleep_timer_expires_at": null}));
        app.players.push(player("two", leader.clone()));
        app.players.push(player("three", leader.clone()));
        app.count_down(1000.0);
        assert_eq!(app.sleep.as_deref(), Some("SLEEP 15:00"), "{field}");
    }
    // Some other speaker's timer is not this one's.
    let mut app = app(json!({"sleep_timer_expires_at": null}));
    app.players.push(player("two", leader));
    app.count_down(1000.0);
    assert_eq!(app.sleep, None);
    // Nor is one last heard of before the connection was lost.
    app.players[0].details = json!({"sleep_timer_expires_at": 1900.0});
    app.connected = false;
    app.count_down(1000.0);
    assert_eq!(app.sleep, None);
}

fn sleep_entries(app: &App) -> Vec<(String, Value)> {
    Menu::new(app)
        .entries
        .into_iter()
        .filter_map(|entry| match entry.action {
            Action::Command(Command::Player {
                name: "sleep_timer/set",
                args,
            }) => Some((entry.label, args)),
            _ => None,
        })
        .collect()
}

#[test]
fn stopping_at_an_end_is_offered_only_where_the_server_can_do_it() {
    let new_server = json!({"sleep_timer_mode": null});
    let book = "library://audiobook/7";
    let mut app = app(new_server.clone());
    app.duration = 240.0;
    app.queue_details =
        json!({"current_item":{"media_item":{"uri":book,"media_type":"audiobook"}}});
    let ends = |app: &App| -> Vec<(String, Value)> {
        sleep_entries(app)
            .into_iter()
            .filter(|(_, args)| args.get("mode").is_some())
            .collect()
    };
    let item = (
        "Sleep timer: end of this audiobook".to_owned(),
        json!({"mode":"end_of_item"}),
    );
    assert_eq!(
        ends(&app),
        std::slice::from_ref(&item),
        "no chapters are known yet"
    );

    app.chapters = Chapters {
        uri: book.into(),
        list: vec![Chapter {
            position: Some(1),
            name: "One".into(),
            start: 0.0,
            end: None,
        }],
    };
    assert_eq!(
        ends(&app),
        [
            item,
            (
                "Sleep timer: end of this chapter".to_owned(),
                json!({"mode":"end_of_chapter"})
            )
        ]
    );
    assert!(
        sleep_entries(&app).len() >= 6,
        "timed sleep stays available"
    );

    // Stopped, or without an end, the server would refuse both.
    app.players[0].state = "idle".into();
    assert_eq!(ends(&app), []);
    app.players[0].state = "playing".into();
    app.duration = 0.0;
    assert_eq!(ends(&app), []);
    app.duration = 240.0;
    // 2.10.x has no such mode, and no field for it.
    app.players[0].details = json!({"sleep_timer_expires_at": null});
    assert_eq!(ends(&app), []);
    assert_eq!(sleep_entries(&app).len(), 4);
}

#[test]
fn a_timer_change_rereads_the_players() {
    let event = json!({"event":"player_sleep_timer_updated","object_id":"one","data":null});
    assert!(matches!(translate(&event), Some(Event::Players)));
}

fn first_rows(app: &mut App, width: u16) -> String {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(width as usize)
        .take(6)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn now_playing_shows_the_timer_and_keeps_the_speakers_name() {
    let mut app = app(json!({"sleep_timer_mode":"end_of_chapter","sleep_timer_expires_at": 1200}));
    app.queue_id = "one".into();
    let wide = first_rows(&mut app, 110);
    assert!(wide.contains("SHUFFLE OFF · REPEAT OFF"));
    assert!(!wide.contains("SLEEP"));
    app.count_down(1000.0);
    let wide = first_rows(&mut app, 110);
    assert!(
        wide.contains("SLEEP AT CHAPTER END 3:20 · SHUFFLE OFF · REPEAT OFF"),
        "{wide}"
    );
    let narrow = first_rows(&mut app, 60);
    assert!(narrow.contains("SLEEP AT CHAPTER END 3:20"), "{narrow}");
    assert!(narrow.contains("NOW PLAYING · SPEAKER ONE"), "{narrow}");
    assert!(!narrow.contains("SHUFFLE"), "{narrow}");
}
