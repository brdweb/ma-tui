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
