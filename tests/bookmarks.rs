//! Bookmarks of the playing audiobook or episode.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ma_tui::{
    bookmarks::{self, Bookmark, Copy},
    controller::{Controller, Request, Update},
    controls::Menu,
    presentation::apply,
    ui::{Action, App, PlayerView},
};
use serde_json::{json, Value};

const BOOK: &str = "library://audiobook/1";

fn key(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn copy() -> Copy {
    Copy {
        media_type: "audiobook".into(),
        provider: "shelf--abc".into(),
        item_id: "b1".into(),
    }
}

fn queue(kind: &str) -> Value {
    json!({"current_item":{
        "media_item":{"uri":BOOK,"media_type":kind,"item_id":"1","provider":"library"},
        "streamdetails":{"media_type":kind,"provider":"shelf--abc","item_id":"b1"}}})
}

fn app(kind: &str) -> App {
    App {
        connected: true,
        schema: Some(bookmarks::SCHEMA),
        selected_id: Some("p".into()),
        players: vec![PlayerView {
            id: "p".into(),
            name: "Speaker".into(),
            available: true,
            state: "playing".into(),
            ..Default::default()
        }],
        queue_details: queue(kind),
        elapsed: 754.9,
        duration: 9000.0,
        ..Default::default()
    }
}

fn labels(menu: &Menu) -> Vec<String> {
    menu.entries.iter().map(|e| e.label.clone()).collect()
}

fn choose(app: &mut App, label: &str) -> Action {
    let menu = app.menu.as_mut().expect("a menu");
    let index = labels(menu).iter().position(|l| l == label);
    menu.cursor = index.unwrap_or_else(|| panic!("{label} in {:?}", labels(menu)));
    key(app, KeyCode::Enter)
}

fn offered(app: &App) -> bool {
    labels(&Menu::new(app))
        .iter()
        .any(|label| label.contains("ookmark"))
}

#[test]
fn bookmarks_are_offered_only_where_the_server_has_them() {
    assert!(offered(&app("audiobook")));
    assert!(offered(&app("podcast_episode")));
    for kind in ["track", "radio"] {
        assert!(!offered(&app(kind)), "{kind}");
    }
    let mut old = app("audiobook");
    for schema in [None, Some(65), Some(bookmarks::SCHEMA - 1)] {
        old.schema = schema;
        assert!(!offered(&old), "{schema:?}");
    }
    apply(&mut old, Update::Schema(bookmarks::SCHEMA));
    assert!(offered(&old));
    // Without stream details the copy that plays is not known.
    let mut unknown = app("audiobook");
    unknown.queue_details["current_item"]["streamdetails"] = Value::Null;
    assert!(!offered(&unknown));
}

#[test]
fn a_bookmark_is_saved_in_the_playing_copy_at_the_position_shown() {
    let mut app = app("audiobook");
    key(&mut app, KeyCode::Char('?'));
    assert_eq!(
        choose(&mut app, "Bookmark this position (12:34)…"),
        Action::None
    );
    // Playback goes on, even to another item, while the name is typed.
    app.elapsed = 900.0;
    app.queue_details["current_item"]["streamdetails"]["item_id"] = json!("b2");
    for c in " A place ".chars() {
        key(&mut app, KeyCode::Char(c));
    }
    let action = key(&mut app, KeyCode::Enter);
    assert_eq!(
        action,
        Action::SetBookmark {
            copy: copy(),
            start: 754.0,
            name: "A place".into()
        }
    );
    assert!(!action.needs_player());
    assert!(app.menu.is_none());
}

#[test]
fn a_bookmark_without_a_name_is_called_by_its_time() {
    let mut app = app("audiobook");
    key(&mut app, KeyCode::Char('?'));
    choose(&mut app, "Bookmark this position (12:34)…");
    assert!(matches!(
        key(&mut app, KeyCode::Enter),
        Action::SetBookmark { name, .. } if name == "12:34"
    ));
    key(&mut app, KeyCode::Char('?'));
    choose(&mut app, "Bookmark this position (12:34)…");
    app.menu.as_mut().unwrap().prompt.as_mut().unwrap().value = "x".repeat(201);
    assert_eq!(key(&mut app, KeyCode::Enter), Action::None);
    assert!(app.menu.as_ref().unwrap().error.contains("200"));
}

#[test]
fn only_the_playing_copys_bookmarks_are_kept_clean_and_in_order() {
    let entry = |start: Value, name: &str, provider: &str| {
        json!({"start":start,"name":name,"provider_instance":provider,"item_id":"b1",
               "stored_by_music_assistant":true})
    };
    let answer = json!([
        entry(json!(90), "Second", "shelf--abc"),
        entry(json!(10.5), "First\u{1b}[2J\nline", "shelf--abc"),
        entry(json!(5), "Another account", "shelf--xyz"),
        entry(json!(-1), "Negative", "shelf--abc"),
        entry(json!("1"), "Not a number", "shelf--abc"),
        {"start":3,"name":"Another file","provider_instance":"shelf--abc","item_id":"b2"},
        "junk",
    ]);
    let found = bookmarks::parse(&answer, &copy());
    assert_eq!(
        found.iter().map(|b| b.start).collect::<Vec<_>>(),
        [10.5, 90.0]
    );
    assert!(found[0].name.starts_with("First") && !found[0].name.contains(['\u{1b}', '\n']));
    assert!(bookmarks::parse(&Value::Null, &copy()).is_empty());
}

fn list(app: &mut App, result: Result<Vec<Bookmark>, String>) {
    key(app, KeyCode::Char('?'));
    assert_eq!(
        choose(app, "Show bookmarks…"),
        Action::LoadBookmarks {
            uri: BOOK.into(),
            copy: copy()
        }
    );
    apply(
        app,
        Update::Bookmarks {
            uri: BOOK.into(),
            copy: copy(),
            result,
        },
    );
}

fn two() -> Vec<Bookmark> {
    let bookmark = |start, name: &str| Bookmark {
        start,
        name: name.into(),
    };
    vec![bookmark(31.7, "A place"), bookmark(3600.0, "60:00")]
}

#[test]
fn choosing_a_bookmark_goes_there_unless_another_item_plays() {
    let mut app = app("audiobook");
    list(&mut app, Ok(two()));
    assert_eq!(
        labels(app.menu.as_ref().unwrap()),
        [
            "0:31 · A place",
            "60:00",
            "Remove 0:31 · A place…",
            "Remove 60:00…"
        ]
    );
    assert_eq!(choose(&mut app, "0:31 · A place"), Action::Seek(31.0));
    assert_eq!(app.elapsed, 31.0);

    list(&mut app, Ok(two()));
    app.queue_details["current_item"]["media_item"]["uri"] = json!("library://audiobook/2");
    assert_eq!(choose(&mut app, "0:31 · A place"), Action::None);
    assert!(app.status.contains("Another item is playing"));
}

#[test]
fn removing_asks_first_and_starts_on_cancel() {
    let mut app = app("audiobook");
    let ask = |app: &mut App| {
        list(app, Ok(two()));
        assert_eq!(choose(app, "Remove 0:31 · A place…"), Action::None);
        let menu = app.menu.as_ref().expect("a question");
        assert_eq!(menu.title, "Remove bookmark 0:31 · A place?");
        assert_eq!(labels(menu), ["Cancel", "Remove it"]);
    };
    ask(&mut app);
    assert_eq!(key(&mut app, KeyCode::Enter), Action::None);
    assert!(app.menu.is_none());
    ask(&mut app);
    assert_eq!(key(&mut app, KeyCode::Esc), Action::None);
    ask(&mut app);
    key(&mut app, KeyCode::Down);
    assert_eq!(
        key(&mut app, KeyCode::Enter),
        Action::RemoveBookmark {
            copy: copy(),
            start: 31.7
        }
    );
}

#[test]
fn an_empty_failed_or_unwanted_list_opens_no_menu() {
    let mut app = app("audiobook");
    list(&mut app, Ok(vec![]));
    assert!(app.menu.is_none());
    assert!(app.status.contains("No bookmarks here yet"));
    list(&mut app, Err("Music Assistant HTTP 500".into()));
    assert!(app.menu.is_none());
    assert_eq!(
        app.status,
        "Could not load bookmarks: Music Assistant HTTP 500"
    );
    // Answered already, so a second answer opens nothing.
    apply(
        &mut app,
        Update::Bookmarks {
            uri: BOOK.into(),
            copy: copy(),
            result: Ok(two()),
        },
    );
    assert!(app.menu.is_none());
}

async fn next(
    commands: &mut tokio::sync::mpsc::UnboundedReceiver<(String, String)>,
) -> (String, String) {
    let limit = std::time::Duration::from_secs(5);
    let received = tokio::time::timeout(limit, commands.recv()).await;
    received.unwrap().unwrap()
}

#[tokio::test]
async fn requests_name_the_copy_and_give_the_position_back_exactly() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    // Floats serde_json's default parser gets wrong in the last digit.
    const ODD: &str = "31.245270191439438";
    let (asked, mut commands) = tokio::sync::mpsc::unbounded_channel();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let (command, body) = loop {
                let mut chunk = [0; 4096];
                let read = socket.read(&mut chunk).await.unwrap_or(0);
                assert!(read > 0);
                bytes.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let Some((_, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                if let Ok(request) = serde_json::from_str::<Value>(body) {
                    let command = request["command"].as_str().unwrap().to_owned();
                    break (command, body.to_owned());
                }
            };
            let answer = match command.as_str() {
                "players/all" => "[]".to_owned(),
                "music/bookmarks" => format!(
                    r#"[{{"name":"Odd","start":{ODD},"provider_instance":"shelf--abc","item_id":"b1"}}]"#
                ),
                _ => "null".to_owned(),
            };
            if command != "players/all" {
                asked.send((command, body)).unwrap();
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                answer.len()
            );
            let _ = socket.write_all((head + &answer).as_bytes()).await;
        }
    });
    let api = ma_tui::api::ApiClient::new(&format!("http://{address}"), "fixture-token").unwrap();
    let mut controller = Controller::start(api, None, false);
    let load = Action::LoadBookmarks {
        uri: BOOK.into(),
        copy: copy(),
    };
    controller
        .requests
        .send(Request::new(None, load))
        .await
        .unwrap();
    let found = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if let Some(Update::Bookmarks { result, .. }) = controller.updates.recv().await {
                return result.unwrap();
            }
        }
    })
    .await
    .unwrap();
    for action in [
        Action::RemoveBookmark {
            copy: copy(),
            start: found[0].start,
        },
        Action::SetBookmark {
            copy: copy(),
            start: 754.0,
            name: "A place".into(),
        },
    ] {
        controller
            .requests
            .send(Request::new(None, action))
            .await
            .unwrap();
    }
    let (command, body) = next(&mut commands).await;
    assert_eq!(command, "music/bookmarks");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["args"],
        json!({"media_type":"audiobook","item_id":"b1",
               "provider_instance_id_or_domain":"shelf--abc"})
    );
    let (command, body) = next(&mut commands).await;
    assert_eq!(command, "music/remove_bookmark");
    assert!(body.contains(&format!("\"start\":{ODD}")), "{body}");
    assert!(body.contains(r#""provider_instance_id":"shelf--abc""#));
    assert!(body.contains(r#""provider_item_id":"b1""#));
    let (command, body) = next(&mut commands).await;
    assert_eq!(command, "music/set_bookmark");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["args"],
        json!({"media_type":"audiobook","provider_instance_id":"shelf--abc",
               "provider_item_id":"b1","start":754.0,"name":"A place"})
    );
    controller.shutdown().await;
}
