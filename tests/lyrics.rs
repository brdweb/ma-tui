//! Reading a track's lyrics and following the timed ones.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ma_tui::{
    controller::{Request, Update},
    lyrics::as_transcript,
    music::Media,
    presentation::{apply, not_sent},
    transcript::{current, timed_cues, Transcript, LIMIT, MAX_CUES},
    ui::{Action, App, Focus, PlayerView},
};
use serde_json::{json, Value};

const URI: &str = "library://track/7";

fn key(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

/// `(start, text)` of each timed line.
fn lines(answer: Value) -> Vec<(f64, String)> {
    timed_cues(&as_transcript(&answer))
        .0
        .into_iter()
        .map(|cue| (cue.start, cue.text))
        .collect()
}

fn line(start: f64, text: &str) -> (f64, String) {
    (start, text.into())
}

#[test]
fn lrc_is_read_in_time_order_without_its_tags_and_word_marks() {
    let lrc = "\u{feff}[ar:Someone]\r\n[length: 03:10]\r\n\
               [00:20.5]<00:20.50>Second <00:21.00>line\r\n\
               [00:10.25] First line\r\n\
               [00:30:75][01:05]Chorus\r\n\
               [100:00.123]Late\r\n";
    assert_eq!(
        lines(json!([null, lrc])),
        [
            line(10.25, "First line"),
            line(20.5, "Second line"),
            line(30.75, "Chorus"),
            line(65.0, "Chorus"),
            line(6000.123, "Late"),
        ]
    );
}

#[test]
fn malformed_timestamps_never_break_the_view() {
    let lrc = "[00:05.00]One\n[00:99.00]two\n[xx:10]three\n[:]\n[\n]\n[1:2:3:4]four\n\
               [-1:00]five\n[00:10.00]<b>Six</b> <3 \u{1b}[2J\n[4294967296:00]\n[00:5é]seven";
    let read = lines(json!([null, lrc]));
    assert_eq!(read.len(), 2, "{read:?}");
    assert_eq!(read[0].0, 5.0);
    assert!(
        read[0].1.starts_with("One [00:99.00]two [xx:10]three"),
        "a line without a usable time continues the one before it: {read:?}"
    );
    assert!(read[1].1.starts_with("Six"), "{read:?}");
    assert!(!read[1].1.contains('\u{1b}'));
}

#[test]
fn a_timestamp_without_words_ends_the_line_before_it() {
    let answer = as_transcript(&json!([
        null,
        "[00:10.00]Verse\n[00:20.00]\n[00:40.00]After the break\n[00:50.00]Last"
    ]));
    let (cues, cut) = timed_cues(&answer);
    assert!(!cut);
    assert_eq!(cues.len(), 3);
    assert_eq!(current(&cues, 5.0), None);
    assert_eq!(current(&cues, 19.9), Some(0));
    assert_eq!(current(&cues, 20.0), None, "nothing is sung in the break");
    assert_eq!(current(&cues, 41.0), Some(1));
    assert_eq!(current(&cues, 500.0), Some(2));
}

#[test]
fn plain_timed_both_and_none_are_told_apart() {
    let body = |answer: Value| match Transcript::parse(&as_transcript(&answer)) {
        Transcript::Text { body, .. } => Some(body),
        Transcript::Missing => None,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        body(json!(["Plain\nwords", null])).as_deref(),
        Some("Plain\nwords")
    );
    assert_eq!(
        body(json!([null, "[00:01.00]A\n[00:02.00]B"])).as_deref(),
        Some("A\nB")
    );
    assert_eq!(
        body(json!(["Plain", "[00:01.00]Timed"])).as_deref(),
        Some("Plain")
    );
    for none in [
        json!([null, null]),
        json!(["", ""]),
        json!(null),
        json!({"a":1}),
    ] {
        assert_eq!(body(none), None);
    }
    // LRC in the tag for plain lyrics, as 2.10 passes it on.
    let misplaced = json!(["[ti:Song]\n[00:01.00]A\n[00:02.00]B", null]);
    assert_eq!(body(misplaced.clone()).as_deref(), Some("A\nB"));
    assert_eq!(lines(misplaced), [line(1.0, "A"), line(2.0, "B")]);
    // Plain lyrics that only mention a time stay whole.
    let mention = "One\nTwo\n[02:30] guitar solo\nThree";
    assert_eq!(body(json!([mention, null])).as_deref(), Some(mention));
    assert_eq!(lines(json!([mention, null])), []);
}

#[test]
fn hostile_lyrics_stay_within_the_transcript_limits() {
    // One long line repeated at many times would otherwise multiply.
    let stamps: String = (0..60)
        .map(|n| format!("[{n:02}:00]"))
        .collect::<String>()
        .repeat(50);
    let answer = as_transcript(&json!([null, format!("{stamps}{}", "x".repeat(LIMIT))]));
    assert!(answer[1].as_array().unwrap().len() <= 2);
    let (cues, cut) = timed_cues(&answer);
    assert!(cut);
    assert!(cues.iter().map(|cue| cue.text.len()).sum::<usize>() <= LIMIT);

    let many = "[00:01.00]a\n".repeat(MAX_CUES + 5000);
    let (cues, cut) = timed_cues(&as_transcript(&json!([null, many])));
    assert!(cut);
    assert_eq!(cues.len(), MAX_CUES);
    // Unclosed marks must not make the reader search the rest every time.
    let started = std::time::Instant::now();
    as_transcript(&json!([null, format!("[00:01.00]{}", "<".repeat(400_000))]));
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

fn playing(uri: &str, kind: &str, elapsed: f64) -> App {
    App {
        connected: true,
        selected_id: Some("p".into()),
        players: vec![PlayerView {
            id: "p".into(),
            name: "Speaker".into(),
            available: true,
            ..Default::default()
        }],
        queue_details: json!({"current_item":{"media_item":{
            "uri":uri,"media_type":kind,"name":"Fixture\u{1b}[2J song"}}}),
        elapsed,
        ..Default::default()
    }
}

fn answer(app: &mut App, uri: &str, result: Result<Value, String>) {
    let uri = uri.into();
    apply(app, Update::Transcript { uri, result });
}

fn song() -> Value {
    as_transcript(&json!([
        null,
        (0..100)
            .map(|n| format!("[{:02}:{:02}.00]Line {n}.\n", n / 12, n % 12 * 5))
            .collect::<String>()
    ]))
}

fn screen(app: &mut App) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 30)).unwrap();
    terminal.draw(|frame| ma_tui::ui::draw(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(110)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_playing_tracks_lyrics_follow_it_until_read_by_hand() {
    let mut app = playing(URI, "track", 250.0);
    let Action::LoadLyrics { uri, title } = key(&mut app, KeyCode::Char('L')) else {
        panic!("a request");
    };
    assert_eq!(uri, URI);
    assert!(!title.contains('\u{1b}'));
    assert!(screen(&mut app).contains("Loading lyrics…"));
    answer(&mut app, URI, Ok(song()));
    let shown = screen(&mut app);
    assert!(shown.contains("LYRICS · LIVE"), "{shown}");
    assert!(shown.contains("▶ Line 50."), "{shown}");
    assert!(!shown.contains("DETAILS"), "{shown}");
    assert!(!shown.contains("Now speaking"), "{shown}");
    app.elapsed = 300.0;
    assert!(screen(&mut app).contains("▶ Line 60."));

    key(&mut app, KeyCode::Home);
    let shown = screen(&mut app);
    assert!(shown.contains("Line 0.") && !shown.contains("▶ Line 60."));
    key(&mut app, KeyCode::End);
    assert!(screen(&mut app).contains("▶ Line 60."));
    // There are no details behind the lyrics to switch to.
    assert_eq!(key(&mut app, KeyCode::Char('t')), Action::None);
    assert!(screen(&mut app).contains("LYRICS · LIVE"));

    // Another track starts: this one's lyrics stay, no longer followed, and
    // the same key moves on.
    app.queue_details["current_item"]["media_item"]["uri"] = json!("library://track/8");
    let shown = screen(&mut app);
    assert!(
        shown.contains("LYRICS") && !shown.contains("LIVE"),
        "{shown}"
    );
    assert!(shown.contains("L lyrics of the playing track"), "{shown}");
    assert!(matches!(
        key(&mut app, KeyCode::Char('L')),
        Action::LoadLyrics { uri, .. } if uri == "library://track/8"
    ));
    // A late answer for the earlier track is not shown for this one.
    answer(&mut app, URI, Ok(song()));
    assert!(screen(&mut app).contains("Loading lyrics…"));
    key(&mut app, KeyCode::Esc);
    assert!(app.details.is_none());
}

#[test]
fn no_lyrics_a_failure_and_a_full_queue_of_commands_each_say_so() {
    let mut app = playing(URI, "track", 0.0);
    let action = key(&mut app, KeyCode::Char('L'));
    answer(&mut app, URI, Ok(as_transcript(&json!([null, null]))));
    assert!(screen(&mut app).contains("No lyrics were found for this track"));
    answer(&mut app, URI, Err("Music Assistant HTTP 500".into()));
    assert!(screen(&mut app).contains("Could not load the lyrics: Music Assistant HTTP 500"));
    not_sent(&mut app, &action);
    assert!(screen(&mut app).contains("Busy: close and try again"));
}

#[test]
fn only_a_track_has_lyrics() {
    for (uri, kind) in [
        ("", ""),
        ("library://radio/1", "radio"),
        ("a://podcast_episode/1", "podcast_episode"),
    ] {
        let mut app = playing(uri, kind, 0.0);
        assert_eq!(key(&mut app, KeyCode::Char('L')), Action::None, "{kind}");
        assert!(app.details.is_none());
        assert!(app.status.to_lowercase().contains("track"));
    }
}

#[test]
fn a_tracks_menu_opens_its_lyrics_without_a_speaker() {
    let mut app = App {
        connected: true,
        focus: Focus::Music,
        ..Default::default()
    };
    let media = |kind: &str| {
        Media::parse(
            &json!({"name":"Song","uri":format!("library://{kind}/7"),"media_type":kind}),
            "",
        )
    };
    ma_tui::music::choose(&mut app, &media("album"));
    let labels = |app: &App| -> Vec<String> {
        let menu = app.menu.as_ref().unwrap();
        menu.entries.iter().map(|e| e.label.clone()).collect()
    };
    assert!(!labels(&app).contains(&"Lyrics".to_owned()));
    ma_tui::music::choose(&mut app, &media("track"));
    let index = labels(&app).iter().position(|l| l == "Lyrics").unwrap();
    app.menu.as_mut().unwrap().cursor = index;
    let action = key(&mut app, KeyCode::Enter);
    assert!(!action.needs_player());
    assert_eq!(
        action,
        Action::LoadLyrics {
            uri: URI.into(),
            title: "Song".into()
        }
    );
    assert!(app.details.as_ref().is_some_and(|d| d.lyrics));
}

#[tokio::test]
async fn the_whole_track_is_sent_and_only_when_asked() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let track = json!({"uri":URI,"item_id":"7","provider":"library","name":"Song",
                       "media_type":"track","metadata":{"description":null}});
    let (asked, mut commands) = tokio::sync::mpsc::unbounded_channel();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let full = track.clone();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let request: Value = loop {
                let mut chunk = [0; 4096];
                let read = socket.read(&mut chunk).await.unwrap_or(0);
                assert!(read > 0);
                bytes.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if let Some(request) = text
                    .split_once("\r\n\r\n")
                    .and_then(|(_, body)| serde_json::from_str(body).ok())
                {
                    break request;
                }
            };
            let command = request["command"].as_str().unwrap().to_owned();
            let body = match command.as_str() {
                "music/item_by_uri" => full.clone(),
                "metadata/get_track_lyrics" => json!([null, "[00:01.00]Sung"]),
                "players/all" => json!([]),
                other => panic!("unexpected command: {other}"),
            }
            .to_string();
            if command != "players/all" {
                asked.send((command, request["args"].clone())).unwrap();
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all((head + &body).as_bytes()).await;
        }
    });
    let api = ma_tui::api::ApiClient::new(&format!("http://{address}"), "fixture-token").unwrap();
    let mut controller = ma_tui::controller::Controller::start(api, None, false);
    controller
        .requests
        .send(Request::new(
            None,
            Action::LoadLyrics {
                uri: URI.into(),
                title: "Song".into(),
            },
        ))
        .await
        .unwrap();
    let (uri, result) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if let Some(Update::Transcript { uri, result }) = controller.updates.recv().await {
                return (uri, result);
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(uri, URI);
    assert_eq!(result.unwrap()[1][0]["text"], "Sung");
    assert_eq!(
        commands.recv().await.unwrap(),
        ("music/item_by_uri".into(), json!({"uri": URI}))
    );
    assert_eq!(
        commands.recv().await.unwrap(),
        ("metadata/get_track_lyrics".into(), json!({"track": track}))
    );
    assert!(commands.try_recv().is_err());
    controller.shutdown().await;
}
