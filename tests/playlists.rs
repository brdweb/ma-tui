//! Removing and moving a playlist's tracks from its page.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ma_tui::{
    api::ApiClient,
    controller::{Controller, Request, Update},
    music::{Media, Target},
    playlists::{demo_edit, Change, SCHEMA},
    presentation::{apply, not_sent},
    ui::{Action, App, Focus},
};
use serde_json::{json, Value};

fn key(app: &mut App, code: KeyCode) -> Action {
    app.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn uri(id: &str) -> String {
    format!("files://track/{id}")
}

fn track(position: u64, id: &str) -> Value {
    json!({"name":format!("Track {id}"),"uri":uri(id),"item_id":id,"provider":"files",
           "media_type":"track","position":position})
}

/// Position 3 is held by a track the server left out of the listing.
fn listing() -> Vec<Value> {
    vec![track(1, "a"), track(2, "b"), track(4, "c")]
}

fn show(app: &mut App, tracks: &[Value]) {
    let items = tracks.iter().map(|t| Media::parse(t, "track")).collect();
    app.music.apply(app.music.generation, Ok((items, None)));
}

/// The playlist's page as it is after opening it from a listing.
fn opened(playlist: Value) -> App {
    let mut app = App {
        connected: true,
        focus: Focus::Music,
        schema: Some(SCHEMA),
        ..Default::default()
    };
    let media = Media::parse(&playlist, "playlist");
    let target = media.open.clone().unwrap();
    app.music.open(target, &media);
    show(&mut app, &listing());
    app
}

fn playlist() -> Value {
    json!({"name":"Mine","uri":"library://playlist/9","item_id":"9","provider":"library",
           "media_type":"playlist","is_editable":true})
}

fn edit(position: u64, id: &str, change: Change) -> Action {
    Action::EditPlaylist {
        playlist_id: "9".into(),
        position,
        uri: uri(id),
        change,
    }
}

fn answer(app: &mut App, change: Change, result: Result<(), &str>) -> Option<Action> {
    apply(
        app,
        Update::PlaylistEdited {
            playlist_id: "9".into(),
            change,
            result: result.map_err(str::to_owned),
        },
    )
}

fn labels(app: &App) -> Vec<String> {
    let menu = app.menu.as_ref().expect("a menu");
    menu.entries.iter().map(|e| e.label.clone()).collect()
}

fn choose(app: &mut App, label: &str) -> Action {
    let index = labels(app).iter().position(|l| l == label);
    app.menu.as_mut().unwrap().cursor = index.unwrap_or_else(|| panic!("{:?}", labels(app)));
    key(app, KeyCode::Enter)
}

#[test]
fn moving_uses_the_servers_positions_and_the_highlight_follows() {
    let mut app = opened(playlist());
    app.music.page.cursor = 1;
    let action = key(&mut app, KeyCode::Char('J'));
    assert_eq!(action, edit(2, "b", Change::MoveTo(4)), "not to row 3");
    assert!(!action.needs_player());

    // The positions shown are out of date until this one is answered.
    assert_eq!(key(&mut app, KeyCode::Char('J')), Action::None);
    assert!(app.status.contains("not finished"));
    assert_eq!(key(&mut app, KeyCode::Delete), Action::None);
    assert!(app.menu.is_none());

    assert!(matches!(
        answer(&mut app, Change::MoveTo(4), Ok(())),
        Some(Action::Browse { target: Target::Playlist { id, .. }, .. }) if id == "9"
    ));
    assert_eq!(app.status, "Moved in the playlist");
    show(&mut app, &[track(1, "a"), track(3, "c"), track(4, "b")]);
    assert_eq!(
        app.music.page.cursor, 2,
        "the moved track stays highlighted"
    );
    assert_eq!(
        key(&mut app, KeyCode::Char('K')),
        edit(4, "b", Change::MoveTo(3))
    );
}

#[test]
fn the_ends_and_older_servers_are_told_apart() {
    let mut app = opened(playlist());
    assert_eq!(key(&mut app, KeyCode::Char('K')), Action::None);
    assert_eq!(app.status, "Already the first track");
    app.music.page.cursor = 2;
    assert_eq!(key(&mut app, KeyCode::Char('J')), Action::None);
    assert_eq!(app.status, "Already the last track");
    for schema in [None, Some(65)] {
        app.schema = schema;
        assert_eq!(key(&mut app, KeyCode::Char('K')), Action::None);
        assert!(app.status.contains("2.11"), "{}", app.status);
        // Removing works there too.
        key(&mut app, KeyCode::Delete);
        assert!(app.menu.take().is_some());
    }
}

#[test]
fn removing_asks_first_and_keeps_the_highlight_in_place() {
    let mut app = opened(playlist());
    app.music.page.cursor = 1;
    assert_eq!(key(&mut app, KeyCode::Delete), Action::None);
    assert_eq!(
        app.menu.as_ref().unwrap().title,
        "Remove Track b from this playlist?"
    );
    assert_eq!(labels(&app), ["Cancel", "Remove it"]);
    assert_eq!(key(&mut app, KeyCode::Enter), Action::None);
    assert!(app.menu.is_none() && !app.music.editing);

    key(&mut app, KeyCode::Delete);
    key(&mut app, KeyCode::Down);
    assert_eq!(key(&mut app, KeyCode::Enter), edit(2, "b", Change::Remove));
    assert!(app.music.editing);
    assert!(answer(&mut app, Change::Remove, Ok(())).is_some());
    show(&mut app, &[track(1, "a"), track(3, "c")]);
    assert_eq!(app.music.page.cursor, 1);
    assert_eq!(app.status, "Removed from the playlist");
}

#[test]
fn the_tracks_menu_offers_only_what_can_work() {
    let mut app = opened(playlist());
    let menu = |app: &mut App, row: usize| {
        let media = app.music.page.items[row].clone();
        ma_tui::music::choose(app, &media);
        labels(app)
            .into_iter()
            .filter(|l| l.starts_with("Move ") || l.contains("this playlist"))
            .collect::<Vec<_>>()
    };
    let remove = "Remove from this playlist…";
    assert_eq!(menu(&mut app, 0), ["Move down", remove]);
    assert_eq!(menu(&mut app, 1), ["Move up", "Move down", remove]);
    assert_eq!(menu(&mut app, 2), ["Move up", remove]);
    app.schema = Some(65);
    assert_eq!(menu(&mut app, 1), [remove]);
    assert_eq!(choose(&mut app, remove), Action::None);
    assert_eq!(labels(&app), ["Cancel", "Remove it"]);
    app.schema = Some(SCHEMA);
    menu(&mut app, 1);
    assert_eq!(choose(&mut app, "Move up"), edit(2, "b", Change::MoveTo(1)));
    assert!(app.music.editing);
}

#[test]
fn other_lists_cannot_be_edited() {
    let mut fixed = playlist();
    fixed["is_editable"] = json!(false);
    let mut foreign = playlist();
    foreign["provider"] = json!("files");
    let album = json!({"name":"Album","uri":"library://album/9","item_id":"9",
                       "provider":"library","media_type":"album","is_editable":true});
    for collection in [fixed, foreign, album] {
        let mut app = opened(collection.clone());
        app.music.page.cursor = 1;
        for code in [KeyCode::Delete, KeyCode::Char('J'), KeyCode::Char('K')] {
            assert_eq!(key(&mut app, code), Action::None, "{collection}");
            assert!(app.menu.is_none(), "{collection}");
        }
        let media = app.music.page.items[1].clone();
        ma_tui::music::choose(&mut app, &media);
        assert!(!labels(&app).iter().any(|l| l.contains("this playlist")));
    }
}

#[test]
fn a_failure_reads_the_page_again_and_lets_the_user_go_on() {
    let mut app = opened(playlist());
    key(&mut app, KeyCode::Char('J'));
    assert!(answer(&mut app, Change::MoveTo(2), Err("the playlist changed")).is_some());
    assert_eq!(app.status, "Playlist not changed: the playlist changed");
    show(&mut app, &listing());
    assert_eq!(app.music.page.cursor, 0);

    let action = key(&mut app, KeyCode::Char('J'));
    not_sent(&mut app, &action);
    assert_eq!(
        key(&mut app, KeyCode::Char('J')),
        edit(1, "a", Change::MoveTo(2))
    );
    // Answered after leaving: the page now shown is left alone.
    app.music.back();
    assert_eq!(answer(&mut app, Change::MoveTo(2), Ok(())), None);
    assert!(!app.music.editing);
}

#[test]
fn the_demo_changes_only_its_own_page() {
    let mut app = opened(playlist());
    let playlist = Target::Playlist {
        id: "sample".into(),
        provider: "library".into(),
    };
    app.music.page.items = ma_tui::music::demo_listing(&playlist);
    let titles = |app: &App| -> String {
        let items = app.music.page.items.iter();
        items.map(|i| i.title.chars().next().unwrap()).collect()
    };
    assert_eq!(titles(&app), "FST");
    demo_edit(&mut app, 1, Change::MoveTo(2));
    assert_eq!((titles(&app).as_str(), app.music.page.cursor), ("SFT", 1));
    demo_edit(&mut app, 3, Change::Remove);
    assert_eq!(titles(&app), "SF");
    demo_edit(&mut app, 9, Change::Remove);
    assert_eq!(titles(&app), "SF");
    let positions: Vec<_> = app.music.page.items.iter().map(|i| i.position).collect();
    assert_eq!(positions, [Some(1), Some(2)]);
}

/// Answers `/info` with `schema` and each command from `reply`, and returns
/// what an edit led to and the commands it took.
async fn run(
    schema: u32,
    change: Change,
    reply: fn(&str, usize) -> (u16, Value),
) -> (Result<(), String>, Vec<(String, Value)>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let seen = calls.clone();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let (status, answer) = loop {
                let mut chunk = [0; 4096];
                let read = socket.read(&mut chunk).await.unwrap_or(0);
                assert!(read > 0);
                bytes.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if text.starts_with("GET /info") && text.contains("\r\n\r\n") {
                    break (
                        200,
                        json!({"server_id":"s","server_version":"2.0.0","schema_version":schema}),
                    );
                }
                let Some((_, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                if let Ok(request) = serde_json::from_str::<Value>(body) {
                    let command = request["command"].as_str().unwrap().to_owned();
                    if command == "players/all" {
                        break (200, json!([]));
                    }
                    let mut seen = seen.lock().unwrap();
                    let earlier = seen.iter().filter(|(name, _)| *name == command).count();
                    seen.push((command.clone(), request["args"].clone()));
                    break reply(&command, earlier);
                }
            };
            let answer = answer.to_string();
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                answer.len()
            );
            let _ = socket.write_all((head + &answer).as_bytes()).await;
        }
    });
    let api = ApiClient::new(&format!("http://{address}"), "fixture-token").unwrap();
    api.refresh_schema().await.unwrap();
    let mut controller = Controller::start(api, None, false);
    let request = Request::new(None, edit(2, "b", change));
    controller.requests.send(request).await.unwrap();
    let result = tokio::time::timeout(std::time::Duration::from_secs(8), async {
        loop {
            if let Some(Update::PlaylistEdited { result, .. }) = controller.updates.recv().await {
                return result;
            }
        }
    })
    .await
    .unwrap();
    controller.shutdown().await;
    let calls = calls.lock().unwrap().clone();
    (result, calls)
}

fn names(calls: &[(String, Value)]) -> Vec<&str> {
    calls
        .iter()
        .map(|(name, _)| name.rsplit('/').next().unwrap())
        .collect()
}

#[tokio::test]
async fn on_2_11_a_removal_names_the_track_and_is_followed_to_its_end() {
    let (result, calls) = run(SCHEMA, Change::Remove, |command, earlier| {
        let status = match (command, earlier) {
            ("tasks/get", 1) => "success",
            _ => "running",
        };
        (200, json!({"id":"t1","status":status}))
    })
    .await;
    assert_eq!(result, Ok(()));
    assert_eq!(names(&calls), ["remove_playlist_tracks", "get", "get"]);
    assert_eq!(
        calls[0].1,
        json!({"db_playlist_id":"9","positions_to_remove":[2],"uris":[uri("b")]})
    );
    assert_eq!(calls[1].1, json!({"task_id":"t1"}));
}

#[tokio::test]
async fn a_task_that_fails_or_cannot_be_read_is_not_reported_as_more_than_it_is() {
    let (result, _) = run(SCHEMA, Change::Remove, |command, _| match command {
        "tasks/get" => (200, json!({"id":"t1","status":"failed"})),
        _ => (200, json!({"id":"t1","status":"pending"})),
    })
    .await;
    assert!(result.unwrap_err().contains("could not change"));
    // A user without the scope to read tasks still gets the page read again.
    let (result, calls) = run(SCHEMA, Change::Remove, |command, _| match command {
        "tasks/get" => (403, json!(null)),
        _ => (200, json!({"id":"t1","status":"pending"})),
    })
    .await;
    assert_eq!(result, Ok(()));
    assert_eq!(names(&calls), ["remove_playlist_tracks", "get"]);
}

#[tokio::test]
async fn on_2_10_the_playlist_is_read_first_and_a_changed_one_is_left_alone() {
    let (result, calls) = run(65, Change::Remove, |command, _| match command {
        "music/playlists/playlist_tracks" => (200, json!(listing())),
        _ => (200, json!({"id":"t1","status":"success"})),
    })
    .await;
    assert_eq!(result, Ok(()));
    assert_eq!(names(&calls), ["playlist_tracks", "remove_playlist_tracks"]);
    assert_eq!(calls[0].1["force_refresh"], true);

    let (result, calls) = run(65, Change::Remove, |_, _| {
        (200, json!([track(1, "b"), track(2, "a")]))
    })
    .await;
    assert_eq!(
        result.unwrap_err(),
        "the playlist changed since it was listed"
    );
    assert_eq!(names(&calls), ["playlist_tracks"], "nothing was removed");
}

#[tokio::test]
async fn a_move_names_the_track_and_a_refusal_says_why_it_may_be() {
    let (result, calls) = run(SCHEMA, Change::MoveTo(4), |_, _| (200, Value::Null)).await;
    assert_eq!(result, Ok(()));
    assert_eq!(
        calls,
        [(
            "music/playlists/move_playlist_track".to_owned(),
            json!({"db_playlist_id":"9","from_position":2,"to_position":4,"uri":uri("b")})
        )]
    );
    let (result, _) = run(SCHEMA, Change::MoveTo(4), |_, _| (400, Value::Null)).await;
    let error = result.unwrap_err();
    assert!(error.contains("400") && error.contains("may have changed"));
}
