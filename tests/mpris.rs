use ma_tui::{
    controls::Command,
    mpris::{self, LoopStatus, MprisCommand, NowPlaying, PlaybackStatus, NO_TRACK},
    ui::{Action, App, PlayerView},
};
use serde_json::json;

#[test]
fn selected_playing_player_maps_to_mpris_snapshot() {
    let app = App {
        connected: true,
        selected_id: Some("living-room".into()),
        players: vec![PlayerView {
            details: json!({"volume_level": 37}),
            id: "living-room".into(),
            name: "Living room".into(),
            state: "playing".into(),
            available: true,
            ..Default::default()
        }],
        queue_id: "living-room".into(),
        queue_details: json!({
            "shuffle_enabled": true,
            "repeat_mode": "one",
            "current_item": {
                "queue_item_id": "item-1",
                "media_item": {
                    "uri": "library://track/1",
                    "artists": [{"name": "A"}, {"name": "B"}],
                    "album": {"name": "X"},
                    "metadata": {"images": [{"proxy_id": "cover123"}]}
                }
            }
        }),
        title: "The Track".into(),
        artist: "Display artist · X".into(),
        elapsed: 12.5,
        duration: 240.0,
        ..App::default()
    };

    let now = mpris::snapshot(&app, "https://ma.example:8095");

    assert_eq!(now.player_name, "Living room");
    assert_eq!(now.track_id, "/io/github/brdweb/MaTui/track/item_2D1");
    assert_eq!(now.playback_status, PlaybackStatus::Playing);
    assert_eq!(now.title, "The Track");
    assert_eq!(now.artist, vec!["A".to_owned(), "B".to_owned()]);
    assert_eq!(now.album, "X");
    assert_eq!(now.length, Some(240_000_000));
    assert_eq!(now.position, 12_500_000);
    assert_eq!(now.volume, Some(0.37));
    assert_eq!(now.shuffle, Some(true));
    assert_eq!(now.loop_status, Some(LoopStatus::Track));
    assert_eq!(
        now.art_url.as_deref(),
        Some("https://ma.example:8095/imageproxy/cover123?size=256&fmt=jpeg")
    );
}

#[test]
fn no_selected_player_has_no_track() {
    let app = App {
        queue_details: json!({
            "current_item": {"queue_item_id": "stale-queue-item"}
        }),
        ..App::default()
    };
    let now = mpris::snapshot(&app, "https://ma.example:8095");

    assert_eq!(now.playback_status, PlaybackStatus::Stopped);
    assert_eq!(now.track_id, NO_TRACK);
}

#[test]
fn selected_player_without_a_queue_item_is_stopped() {
    let app = App {
        connected: true,
        selected_id: Some("living-room".into()),
        players: vec![PlayerView {
            id: "living-room".into(),
            state: "playing".into(),
            available: true,
            ..Default::default()
        }],
        title: "Stale track".into(),
        duration: 240.0,
        ..App::default()
    };
    let now = mpris::snapshot(&app, "https://ma.example:8095");

    assert_eq!(now.playback_status, PlaybackStatus::Stopped);
    assert_eq!(now.track_id, NO_TRACK);
    assert!(now.title.is_empty());
    assert_eq!(now.length, None);
}

fn seekable() -> NowPlaying {
    NowPlaying {
        track_id: "/io/github/brdweb/MaTui/track/current".into(),
        length: Some(100_000_000),
        position: 50_000_000,
        can_control: true,
        can_seek: true,
        can_go_next: true,
        can_go_previous: true,
        ..NowPlaying::default()
    }
}

#[test]
fn stale_set_position_is_ignored() {
    assert_eq!(
        mpris::action(
            MprisCommand::SetPosition {
                track_id: "/io/github/brdweb/MaTui/track/stale".into(),
                position: 10_000_000,
            },
            &seekable(),
            "queue",
        ),
        None
    );
}

#[test]
fn seek_is_clamped_to_the_current_length() {
    let now = seekable();
    assert_eq!(
        mpris::action(MprisCommand::Seek(-100_000_000), &now, "queue"),
        Some(Action::Seek(0.0))
    );
    assert_eq!(
        mpris::action(MprisCommand::Seek(100_000_000), &now, "queue"),
        Some(Action::Seek(100.0))
    );
}

#[test]
fn volume_maps_to_the_server_percentage() {
    let now = NowPlaying {
        can_control: true,
        ..NowPlaying::default()
    };

    assert_eq!(
        mpris::action(MprisCommand::SetVolume(0.37), &now, "queue"),
        Some(Action::Command(Command::Player {
            name: "volume_set",
            args: json!({"volume_level": 37}),
        }))
    );
}

#[test]
fn track_loop_maps_to_repeat_one() {
    let now = NowPlaying {
        can_control: true,
        loop_status: Some(LoopStatus::None),
        ..NowPlaying::default()
    };

    assert_eq!(
        mpris::action(
            MprisCommand::SetLoopStatus(LoopStatus::Track),
            &now,
            "queue",
        ),
        Some(Action::Command(Command::Queue {
            id: "queue".into(),
            name: "repeat",
            args: json!({"repeat_mode": "one"}),
        }))
    );
}

#[test]
fn empty_queue_has_no_shuffle_mode() {
    let now = mpris::snapshot(&App::default(), "https://ma.example:8095");

    assert_eq!(now.shuffle, None);
    assert_eq!(
        mpris::action(MprisCommand::SetShuffle(true), &now, ""),
        None
    );
}

/// Real 8x8 solid-red baseline JPEG (same synthetic fixture as tests/artwork.rs).
fn red_jpeg() -> Vec<u8> {
    const BYTES: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xDB, 0x00, 0x43, 0x00, 0x03, 0x02, 0x02, 0x03, 0x02,
        0x02, 0x03, 0x03, 0x03, 0x03, 0x04, 0x03, 0x03, 0x04, 0x05, 0x08, 0x05, 0x05, 0x04, 0x04,
        0x05, 0x0A, 0x07, 0x07, 0x06, 0x08, 0x0C, 0x0A, 0x0C, 0x0C, 0x0B, 0x0A, 0x0B, 0x0B, 0x0D,
        0x0E, 0x12, 0x10, 0x0D, 0x0E, 0x11, 0x0E, 0x0B, 0x0B, 0x10, 0x16, 0x10, 0x11, 0x13, 0x14,
        0x15, 0x15, 0x15, 0x0C, 0x0F, 0x17, 0x18, 0x16, 0x14, 0x18, 0x12, 0x14, 0x15, 0x14, 0xFF,
        0xDB, 0x00, 0x43, 0x01, 0x03, 0x04, 0x04, 0x05, 0x04, 0x05, 0x09, 0x05, 0x05, 0x09, 0x14,
        0x0D, 0x0B, 0x0D, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14,
        0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14,
        0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14,
        0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0x14, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x08,
        0x00, 0x08, 0x03, 0x01, 0x11, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xFF, 0xC4, 0x00,
        0x14, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x08, 0xFF, 0xC4, 0x00, 0x14, 0x10, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xC4, 0x00, 0x15,
        0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x07, 0x09, 0xFF, 0xC4, 0x00, 0x14, 0x11, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xDA, 0x00, 0x0C,
        0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3F, 0x00, 0x3A, 0x03, 0x15, 0x4D, 0xFF,
        0xD9,
    ];
    BYTES.to_vec()
}

fn unpack_image_data(
    hints: &std::collections::HashMap<String, zbus::OwnedVariant>,
) -> (String, i32, i32, i32, bool, i32, i32, Vec<u8>) {
    let value = hints.get("image-data").expect("image-data hint present");
    let structure: &zbus::Structure<'_> = value.try_into().expect("image-data is a structure");
    let signature = structure.signature().to_string();
    let fields = structure.fields();
    assert_eq!(fields.len(), 7);
    let width = i32::try_from(&fields[0]).unwrap();
    let height = i32::try_from(&fields[1]).unwrap();
    let rowstride = i32::try_from(&fields[2]).unwrap();
    let has_alpha = bool::try_from(&fields[3]).unwrap();
    let bits_per_sample = i32::try_from(&fields[4]).unwrap();
    let channels = i32::try_from(&fields[5]).unwrap();
    let data = Vec::<u8>::try_from(fields[6].try_clone().unwrap()).unwrap();
    (
        signature,
        width,
        height,
        rowstride,
        has_alpha,
        bits_per_sample,
        channels,
        data,
    )
}

#[test]
fn notification_hints_encodes_spec_compliant_rgba_image_data() {
    assert!(mpris::notification_hints(None).is_empty());

    let art = ma_tui::artwork::test_pattern(16);
    let hints = mpris::notification_hints(Some(&art));
    let (sig, width, height, rowstride, has_alpha, bits, channels, data) =
        unpack_image_data(&hints);
    assert_eq!(sig, "(iiibiiay)");
    assert_eq!((width, height, rowstride), (16, 16, 64));
    assert!(has_alpha);
    assert_eq!((bits, channels), (8, 4));
    assert_eq!(data.len(), 16 * 16 * 4);
    assert_eq!(
        &data[..4],
        &[art.pixels()[0], art.pixels()[1], art.pixels()[2], 255]
    );
}

#[test]
fn notification_hints_downscales_oversized_art() {
    let art = ma_tui::artwork::test_pattern(512);
    let hints = mpris::notification_hints(Some(&art));
    let (sig, width, height, rowstride, has_alpha, bits, channels, data) =
        unpack_image_data(&hints);
    assert_eq!(sig, "(iiibiiay)");
    assert_eq!((width, height, rowstride), (256, 256, 1024));
    assert!(has_alpha);
    assert_eq!((bits, channels), (8, 4));
    assert_eq!(data.len(), 256 * 256 * 4);
}

#[tokio::test]
async fn notification_art_fetch_caches_same_url_and_falls_back_on_errors() {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_server = hits.clone();
    let jpeg = red_jpeg();
    let server = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut buf = [0u8; 1024];
            let Ok(n) = socket.read(&mut buf).await else {
                continue;
            };
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            if path == "/cover" {
                hits_server.fetch_add(1, Ordering::SeqCst);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    jpeg.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(&jpeg).await;
            } else if path == "/redirect" {
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: /cover\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
            } else if path == "/bad" {
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nnot jpeg",
                    )
                    .await;
            } else {
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
            }
        }
    });

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let mut cache = None;
    let base = format!("http://{addr}");
    let cover_url = format!("{base}/cover");

    let art = mpris::resolve_notification_art(&client, Some(&cover_url), &mut cache)
        .await
        .expect("valid cover JPEG decodes");
    assert_eq!((art.width(), art.height()), (8, 8));
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    let cached = mpris::resolve_notification_art(&client, Some(&cover_url), &mut cache)
        .await
        .expect("cache hit returns cover");
    assert_eq!(cached, art);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    for bad in [
        None,
        Some("file:///etc/passwd"),
        Some(&format!("{base}/missing")[..]),
        Some(&format!("{base}/redirect")[..]),
        Some(&format!("{base}/bad")[..]),
    ] {
        assert!(
            mpris::resolve_notification_art(&client, bad, &mut cache)
                .await
                .is_none(),
            "expected None for {bad:?}"
        );
    }
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    server.abort();
}
