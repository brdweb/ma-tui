//! Playback positions are as old as the server says they are.
use ma_tui::{
    api::Queue,
    clock::{age, http_date, server_now},
    controller::Update,
    mpris,
    presentation::apply,
    ui::{App, PlayerView},
};
use serde_json::json;
use std::time::{Duration, Instant};

#[test]
fn http_dates_are_read() {
    for (text, seconds) in [
        ("Thu, 01 Jan 1970 00:00:00 GMT", 0.0),
        ("Sun, 06 Nov 1994 08:49:37 GMT", 784_111_777.0),
        ("Tue, 29 Feb 2000 23:59:59 GMT", 951_868_799.0),
        ("Wed, 01 Mar 2000 00:00:00 GMT", 951_868_800.0),
        ("Fri, 25 Dec 2026 15:11:00 GMT", 1_798_211_460.0),
    ] {
        assert_eq!(http_date(text), Some(seconds), "{text}");
    }
    for text in [
        "",
        "now",
        "Sun, 06 Nov 1994",
        "Sun, 06 Foo 1994 08:49:37 GMT",
        "Sun, 06 Nov 1994 08:49 GMT",
        "Sun, 06 Nov 1994 99:49:37 GMT",
    ] {
        assert_eq!(http_date(text), None, "{text}");
    }
}

#[test]
fn only_clocks_that_clearly_differ_are_corrected() {
    let date = "Thu, 01 Jan 1970 00:01:40 GMT";
    assert_eq!(server_now(100.9, date), Some(100.9));
    assert_eq!(server_now(99.8, date), Some(99.8));
    assert_eq!(server_now(130.0, date), Some(100.5));
    assert_eq!(server_now(0.0, date), Some(100.5));
}

#[test]
fn a_position_counts_from_when_it_was_measured() {
    let queue = |state| json!({"state": state, "elapsed_time_last_updated": 100.0});
    assert_eq!(age(&queue("playing"), 100.75), Duration::from_millis(750));
    assert_eq!(age(&queue("paused"), 130.0), Duration::ZERO);
    assert_eq!(age(&queue("playing"), 99.0), Duration::ZERO);
    assert_eq!(age(&queue("playing"), 90_000.0), Duration::ZERO);
    assert_eq!(age(&json!({"state": "playing"}), 100.0), Duration::ZERO);

    let now = Instant::now();
    let mut app = App {
        connected: true,
        selected_id: Some("p".into()),
        players: vec![PlayerView {
            id: "p".into(),
            available: true,
            state: "playing".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let queue = Queue {
        id: "q".into(),
        elapsed: 60.0,
        measured: now.checked_sub(Duration::from_millis(900)),
        duration: 200.0,
        ..Default::default()
    };
    apply(&mut app, Update::Queue("p".into(), Ok(queue)));
    app.advance(now);
    assert!((app.elapsed - 60.9).abs() < 0.001, "{}", app.elapsed);
}

#[test]
fn mpris_snapshot_counts_from_when_the_queue_was_measured() {
    let mut app = App {
        connected: true,
        selected_id: Some("p".into()),
        players: vec![PlayerView {
            id: "p".into(),
            available: true,
            state: "playing".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let queue = Queue {
        id: "q".into(),
        details: json!({"current_item": {"queue_item_id": "item-1"}}),
        elapsed: 60.0,
        measured: Instant::now().checked_sub(Duration::from_secs(3)),
        duration: 200.0,
        ..Default::default()
    };
    // `tick()` takes the MPRIS snapshot before `terminal_ui::run` calls `advance()`.
    apply(&mut app, Update::Queue("p".into(), Ok(queue)));
    let now = mpris::snapshot(&app, "https://ma.example:8095");
    assert!(
        now.position >= 62_900_000 && now.position <= 64_000_000,
        "expected ~63s in microseconds, got {}",
        now.position
    );
}

#[test]
fn a_seek_is_not_undone_by_positions_from_before_it() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let mut app = App {
        connected: true,
        selected_id: Some("p".into()),
        players: vec![PlayerView {
            id: "p".into(),
            available: true,
            state: "playing".into(),
            ..Default::default()
        }],
        queue_id: "q".into(),
        duration: 200.0,
        elapsed: 20.0,
        ..Default::default()
    };
    let tell = |app: &mut App, seconds| apply(app, Update::Elapsed("q".into(), seconds));
    app.seek_to(100.0);
    tell(&mut app, 21.0);
    assert_eq!(app.elapsed, 100.0, "still the old one");
    tell(&mut app, 0.0);
    assert_eq!(app.elapsed, 100.0, "a player that starts over");
    tell(&mut app, 99.2);
    assert_eq!(app.elapsed, 99.2, "a correction");
    let later = Instant::now() + Duration::from_secs(3);
    assert!(!app.expire_seek(later), "nothing was left out");
    tell(&mut app, 21.0);
    assert_eq!(app.elapsed, 21.0, "the server is believed again");

    // Keyboard seeks go through the same guard.
    app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    assert_eq!(app.elapsed, 31.0);
    tell(&mut app, 21.5);
    assert_eq!(app.elapsed, 31.0, "keyboard seek keeps its target");
    assert!(app.expire_seek(Instant::now() + Duration::from_secs(3)));
    assert_eq!(app.elapsed, 21.5);

    // A seek that did not work is given up.
    app.seek_to(100.0);
    tell(&mut app, 22.0);
    assert!(!app.expire_seek(Instant::now()));
    assert_eq!(app.elapsed, 100.0);
    assert!(app.expire_seek(later + Duration::from_secs(1)));
    assert_eq!(app.elapsed, 22.0);

    // Another track starts where the server says.
    app.seek_to(100.0);
    let queue = Queue {
        id: "q".into(),
        details: json!({"current_item": {"queue_item_id": "next"}}),
        elapsed: 1.0,
        duration: 200.0,
        ..Default::default()
    };
    app.selected_id = None;
    apply(&mut app, Update::Queue("p".into(), Ok(queue.clone())));
    assert_eq!(app.elapsed, 100.0, "another player's");
    app.selected_id = Some("p".into());
    apply(&mut app, Update::Queue("p".into(), Ok(queue)));
    assert_eq!(app.elapsed, 1.0);
}

#[test]
fn a_track_is_not_shown_from_its_top_when_the_next_one_starts() {
    let track = |id: &str, elapsed, repeat: &str| Queue {
        id: "q".into(),
        details: json!({"state": "playing", "repeat_mode": repeat,
            "current_item": {"queue_item_id": id}}),
        elapsed,
        duration: 200.0,
        ..Default::default()
    };
    let read = |app: &mut App, queue| apply(app, Update::Queue("p".into(), Ok(queue)));
    let tell = |app: &mut App, seconds| apply(app, Update::Elapsed("q".into(), seconds));
    let after = |seconds| Instant::now() + Duration::from_secs(seconds);
    let mut app = App {
        selected_id: Some("p".into()),
        ..Default::default()
    };
    read(&mut app, track("one", 198.0, "all"));
    let at = app.elapsed;

    // The position comes first, by itself or with the item from before.
    tell(&mut app, 0.2);
    read(&mut app, track("one", 0.5, "all"));
    app.advance(after(1));
    assert_eq!(app.elapsed, at, "the end of the last one stays");
    // MPRIS only exposes a position when the selected player is in `players`.
    app.players.push(PlayerView {
        id: "p".into(),
        available: true,
        state: "playing".into(),
        ..Default::default()
    });
    assert_eq!(
        mpris::snapshot(&app, "https://ma.example:8095").position,
        (at * 1_000_000.0) as i64,
        "MPRIS also holds the end of the last track"
    );
    app.players.clear();
    assert!(!app.expire_held(after(1)));
    read(&mut app, track("two", 0.9, "all"));
    assert_eq!(app.elapsed, 0.9);
    assert!(!app.expire_held(after(9)));

    // Without another track it did start over.
    read(&mut app, track("two", 100.0, "all"));
    tell(&mut app, 0.0);
    assert_eq!(app.elapsed, 100.0);
    assert!(app.expire_held(after(4)));
    assert_eq!(app.elapsed, 0.0);

    // After a skip it takes longer to be sure.
    read(&mut app, track("two", 100.0, "all"));
    ma_tui::presentation::sent(&mut app, &ma_tui::ui::Action::Next, Instant::now());
    tell(&mut app, 0.0);
    assert!(!app.expire_held(after(6)));
    assert!(app.expire_held(after(11)));

    // One that repeats, and one that was stopped, is there at once.
    read(&mut app, track("two", 100.0, "all"));
    tell(&mut app, 0.0);
    assert_eq!(app.elapsed, 100.0);
    read(&mut app, track("two", 0.0, "one"));
    assert_eq!(app.elapsed, 0.0);
    read(&mut app, track("two", 100.0, "all"));
    let mut stopped = track("two", 0.0, "all");
    stopped.details["state"] = json!("idle");
    read(&mut app, stopped);
    assert_eq!(app.elapsed, 0.0);
}
