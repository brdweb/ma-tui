use ma_tui::{
    api::{Player, Queue},
    controller::Update,
    controls::{InputKind, PromptTarget},
    music::{Kind, Media, Order, Target},
    presentation::{apply, local_audio_line, local_audio_status_line},
    ui::{Action, App, PlayerView, TrackView},
};

#[test]
fn stale_queue_cannot_overwrite_new_player_and_highlight_survives_reorder() {
    let mut app = App {
        selected_id: Some("new".into()),
        title: "New player".into(),
        players: vec![PlayerView {
            id: "highlighted".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    apply(
        &mut app,
        Update::Queue(
            "old".into(),
            Ok(Queue {
                current_title: "Old track".into(),
                ..Default::default()
            }),
        ),
    );
    assert_eq!(app.title, "New player");
    apply(
        &mut app,
        Update::Players(vec![
            Player {
                id: "other".into(),
                name: "First".into(),
                ..Default::default()
            },
            Player {
                id: "highlighted".into(),
                name: "Second".into(),
                ..Default::default()
            },
        ]),
    );
    assert_eq!(app.player_cursor, 1);
    apply(&mut app, Update::Offline("Connection failed".into()));
    assert!(!app.connected);
    assert!(app.status.contains("stale"));
}

#[test]
fn metadata_is_not_allowed_to_emit_terminal_control_characters() {
    let mut app = App::default();
    apply(
        &mut app,
        Update::Players(vec![Player {
            id: "id".into(),
            name: "bad\x1b]52;payload\x07\nname".into(),
            ..Default::default()
        }]),
    );
    assert!(!app.players[0].name.chars().any(char::is_control));
    assert_eq!(app.players[0].id, "id");
}

#[test]
fn local_selection_resolves_universal_wrapper_and_preserves_user_selection() {
    use ma_tui::presentation::select_local;
    let mut app = App {
        connected: true,
        players: vec![
            PlayerView {
                id: "remote".into(),
                available: true,
                name: "MA-TUI".into(),
                ..Default::default()
            },
            PlayerView {
                id: "wrapper".into(),
                available: true,
                details: serde_json::json!({"output_protocols":[{"output_protocol_id":"local-sendspin"}]}),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(
        select_local(&mut app, "local-sendspin"),
        Some("wrapper".into())
    );
    assert_eq!(app.player_cursor, 1);
    app.selected_id = Some("remote".into());
    assert_eq!(select_local(&mut app, "local-sendspin"), None);
    assert_eq!(app.selected_id.as_deref(), Some("remote"));
    app.selected_id = None;
    app.players[1].available = false;
    assert_eq!(select_local(&mut app, "local-sendspin"), None);
    app.players[1].id = "local-sendspin".into();
    app.players[1].available = true;
    app.players[1].details = serde_json::Value::Null;
    assert_eq!(
        select_local(&mut app, "local-sendspin"),
        Some("local-sendspin".into())
    );
}

/// Music Assistant 2.11.1 as recorded: the player has its own id, its output is
/// `native`, and only `protocols` names the Sendspin client that registered.
#[test]
fn local_selection_finds_the_endpoint_behind_a_server_assigned_player_id() {
    use ma_tui::presentation::{matches_endpoint, select_local};
    let mut app = App {
        connected: true,
        players: vec![PlayerView {
            id: "pl0123456789ab".into(),
            available: true,
            details: serde_json::json!({
                "provider":"sendspin",
                "output_protocols":[{"output_protocol_id":"native","protocol_domain":"sendspin","is_native":true}],
                "protocols":[{"protocol_id":"local-sendspin","domain":"sendspin","role":"native"}],
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(!matches_endpoint(&app.players[0], "another-endpoint"));
    assert!(!matches_endpoint(&app.players[0], ""));
    assert_eq!(
        select_local(&mut app, "local-sendspin"),
        Some("pl0123456789ab".into())
    );
}

/// A position from the event stream belongs to one queue, not to whatever
/// happens to be on screen.
#[test]
fn a_position_event_applies_only_to_the_displayed_queue() {
    let mut app = App {
        queue_id: "q1".into(),
        elapsed: 5.0,
        duration: 200.0,
        ..Default::default()
    };
    apply(&mut app, Update::Elapsed("other".into(), 99.0));
    assert_eq!(app.elapsed, 5.0, "another queue's position is not ours");
    assert!(
        app.elapsed_at.is_none(),
        "and it does not re-anchor the clock"
    );

    apply(&mut app, Update::Elapsed("q1".into(), 42.0));
    assert_eq!(app.elapsed, 42.0);
    assert!(
        app.elapsed_at.is_some(),
        "the position carries on from what the server reported"
    );
}

#[test]
fn media_events_update_mapped_browser_search_and_current_rows() {
    let mut app = App::default();
    app.music.page.items = vec![Media::parse(
        &serde_json::json!({
            "name":"Provider track",
            "item_id":"provider-track",
            "provider":"spotify--account",
            "media_type":"track",
            "uri":"spotify://track/provider-track",
        }),
        "",
    )];
    app.results = vec![TrackView {
        media: Some(Media::parse(
            &serde_json::json!({
                "name":"Domain-mapped track",
                "item_id":"provider-track",
                "provider":"spotify",
                "media_type":"track",
                "uri":"spotify://track/domain-track",
            }),
            "",
        )),
        ..Default::default()
    }];
    app.queue_details = serde_json::json!({
        "current_item": {
            "media_item": {
                "name":"Current provider track",
                "item_id":"provider-track",
                "provider":"spotify",
                "media_type":"track",
                "uri":"spotify://track/current-track",
            }
        }
    });
    let item = serde_json::json!({
        "name":"Library track",
        "item_id":"library-track",
        "provider":"library",
        "media_type":"track",
        "uri":"library://track/library-track",
        "favorite":true,
        "provider_mappings":[
            {
                "item_id":"provider-track",
                "provider_instance":"spotify--account",
                "provider_domain":"spotify",
            }
        ],
    });
    assert_eq!(
        apply(
            &mut app,
            Update::MediaItem {
                uri: "library://track/library-track".into(),
                item: Some(item),
            },
        ),
        None
    );
    for media in [
        &app.music.page.items[0],
        app.results[0].media.as_ref().expect("search media"),
    ] {
        assert!(media.favorite);
        assert!(media.in_library);
    }
    assert_eq!(
        app.queue_details["current_item"]["media_item"]["favorite"], true,
        "the F shortcut reads the event-updated queue item"
    );

    apply(
        &mut app,
        Update::MediaItem {
            uri: "spotify://track/provider-track".into(),
            item: None,
        },
    );
    assert!(
        !app.music.page.items[0].in_library,
        "a deletion clears the direct row's library membership"
    );
}

#[test]
fn a_favorite_event_reloads_the_visible_favorites_listing() {
    let target = Target::Library {
        kind: Kind::Tracks,
        offset: 0,
        favorite: true,
        search: None,
        order: Order::Name,
    };
    let mut app = App::default();
    app.music.page.target = target.clone();
    app.music.page.items = vec![Media::parse(
        &serde_json::json!({
            "name":"Library track",
            "item_id":"library-track",
            "provider":"library",
            "media_type":"track",
            "uri":"library://track/library-track",
            "favorite":false,
        }),
        "",
    )];
    assert_eq!(
        apply(
            &mut app,
            Update::MediaItem {
                uri: "library://track/library-track".into(),
                item: Some(serde_json::json!({
                    "name":"Library track",
                    "item_id":"library-track",
                    "provider":"library",
                    "media_type":"track",
                    "uri":"library://track/library-track",
                    "favorite":true,
                    "provider_mappings":[],
                })),
            },
        ),
        Some(Action::Browse {
            generation: 1,
            target,
        })
    );
}

#[test]
fn playlist_updates_open_picker_or_report_the_failure() {
    let playlist = |id, title| {
        Media::parse(
            &serde_json::json!({
                "name":title,
                "item_id":id,
                "provider":"library",
                "media_type":"playlist",
                "uri":format!("library://playlist/{id}"),
            }),
            "playlist",
        )
    };
    let mut app = App {
        selected_id: Some("speaker".into()),
        ..Default::default()
    };
    assert_eq!(
        apply(
            &mut app,
            Update::Playlists {
                uri: "library://track/1".into(),
                result: Ok(vec![playlist("one", "Road trip"), playlist("two", "Work")]),
            },
        ),
        None
    );
    let menu = app.menu.as_ref().expect("playlist picker");
    assert_eq!(menu.title, "Add to playlist");
    assert_eq!(menu.player.as_deref(), Some("speaker"));
    assert_eq!(
        menu.entries
            .iter()
            .map(|entry| (entry.section, entry.label.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("Playlists", "Road trip"),
            ("Playlists", "Work"),
            ("New", "New playlist…")
        ]
    );
    assert!(matches!(
        &menu.entries[0].action,
        Action::AddToPlaylist { playlist_id, uri }
            if playlist_id == "one" && uri == "library://track/1"
    ));
    assert!(matches!(
        &menu.entries[1].action,
        Action::AddToPlaylist { playlist_id, uri }
            if playlist_id == "two" && uri == "library://track/1"
    ));
    assert!(matches!(
        &menu.entries[2].action,
        Action::Prompt(prompt)
            if prompt.label == "New playlist name"
                && prompt.kind == InputKind::Text
                && prompt.value.is_empty()
                && matches!(
                    &prompt.target,
                    PromptTarget::CreatePlaylist { uri: Some(uri) }
                        if uri == "library://track/1"
                )
    ));
    assert_eq!(
        apply(
            &mut app,
            Update::Playlists {
                uri: "library://track/1".into(),
                result: Ok(vec![]),
            },
        ),
        None
    );
    let empty = app.menu.as_ref().expect("new playlist entry");
    assert_eq!(empty.entries.len(), 1);
    assert_eq!(empty.entries[0].section, "New");
    assert_eq!(empty.entries[0].label, "New playlist…");

    let mut failed = App::default();
    apply(
        &mut failed,
        Update::Playlists {
            uri: "library://track/1".into(),
            result: Err("permission denied".into()),
        },
    );
    assert!(failed.menu.is_none());
    assert_eq!(failed.status, "Could not load playlists: permission denied");
}

#[test]
fn local_audio_line_shows_current_file_format_when_ma_supplies_it() {
    let flac = serde_json::json!({
        "current_item": {"media_item": {
            "provider": "library",
            "item_id": "library-track",
            "provider_mappings": [{
                "provider_instance": "filesystem--music",
                "item_id": "file-track",
                "audio_format": {
                    "content_type": "audio/x-flac",
                    "sample_rate": 96000,
                    "bit_depth": 24,
                    "channels": 2
                }
            }]
        }}
    });
    assert_eq!(
        local_audio_line("ready", &flac),
        "Local audio · ready · FLAC 96 kHz 24-bit stereo"
    );

    let mp3 = serde_json::json!({
        "current_item": {"streamdetails": {"audio_format": {
            "content_type": "audio/mpeg",
            "bit_rate": 320000,
            "sample_rate": 44100
        }}}
    });
    assert_eq!(
        local_audio_line("playing", &mp3),
        "Local audio · playing · MP3 320 kbps 44.1 kHz"
    );

    let legacy = serde_json::json!({
        "current_item": {"media_item": {"metadata": {"audio_format": {
            "content_type": "m4a",
            "codec_type": "aac",
            "bit_rate": 256000
        }}}}
    });
    assert_eq!(
        local_audio_line("ready", &legacy),
        "Local audio · ready · AAC 256 kbps",
        "legacy metadata remains a fallback, and codec overrides container"
    );
}

#[test]
fn local_audio_line_prefers_stream_then_matching_provider_mapping() {
    let queue = serde_json::json!({
        "current_item": {
            "streamdetails": {"audio_format": {
                "content_type": "audio/mpeg", "bit_rate": 320000
            }},
            "media_item": {
                "provider": "filesystem--music",
                "item_id": "file-track",
                "provider_mappings": [
                    {
                        "provider_instance": "other--music",
                        "item_id": "other-track",
                        "audio_format": {"content_type": "flac", "bit_depth": 16}
                    },
                    {
                        "provider_instance": "filesystem--music",
                        "item_id": "file-track",
                        "audio_format": {"content_type": "flac", "bit_depth": 24}
                    }
                ],
                "metadata": {"audio_format": {"content_type": "aac"}}
            }
        }
    });
    assert_eq!(
        local_audio_line("playing", &queue),
        "Local audio · playing · MP3 320 kbps"
    );
    let mut without_stream = queue;
    without_stream["current_item"]
        .as_object_mut()
        .unwrap()
        .remove("streamdetails");
    assert_eq!(
        local_audio_line("playing", &without_stream),
        "Local audio · playing · FLAC 24-bit",
        "matching mapping wins over an unrelated mapping and legacy metadata"
    );
}

#[test]
fn local_audio_line_omits_missing_or_malformed_file_metadata() {
    assert_eq!(
        local_audio_line("recovering", &serde_json::Value::Null),
        "Local audio · recovering"
    );
    let stream_without_format = serde_json::json!({
        "current_item": {
            "streamdetails": {"audio_format": null},
            "media_item": {"provider_mappings": [{
                "audio_format": {"content_type": "flac", "bit_depth": 24}
            }]}
        }
    });
    assert_eq!(
        local_audio_line("failed", &stream_without_format),
        "Local audio · failed",
        "an available streamdetails object must not be replaced by a mapping's quality"
    );
    let malformed_mapping = serde_json::json!({
        "current_item": {"media_item": {"provider_mappings": [
            null,
            {"audio_format": null},
            {"audio_format": {"content_type": ["flac"], "bit_rate": -1}}
        ]}}
    });
    assert_eq!(
        local_audio_line("failed", &malformed_mapping),
        "Local audio · failed"
    );
    let malformed = serde_json::json!({
        "current_item": {"media_item": {"metadata": {"audio_format": {
            "content_type": ["flac"],
            "bit_rate": -1,
            "sample_rate": "96000",
            "bit_depth": -24,
            "channels": 20
        }}}}
    });
    assert_eq!(local_audio_line("ready", &malformed), "Local audio · ready");

    let partial = serde_json::json!({
        "current_item": {"media_item": {"metadata": {"audio_format": {
            "content_type": "flac",
            "bit_rate": "320000",
            "sample_rate": 12345,
            "bit_depth": 0,
            "channels": 20
        }}}}
    });
    assert_eq!(
        local_audio_line("failed", &partial),
        "Local audio · failed · FLAC"
    );
}

#[test]
fn local_audio_status_line_allows_only_fixed_reconnect_reasons() {
    assert_eq!(
        local_audio_status_line(
            "reconnecting",
            "Audio proxy disconnected",
            &serde_json::Value::Null,
        ),
        "Local audio · reconnecting · connection lost"
    );
    assert_eq!(
        local_audio_status_line(
            "failed",
            "Audio worker queue overflow",
            &serde_json::Value::Null,
        ),
        "Local audio · failed · worker queue overflow"
    );
    assert_eq!(
        local_audio_status_line(
            "reconnecting",
            "untrusted peer detail \u{1b}[2J",
            &serde_json::Value::Null,
        ),
        "Local audio · reconnecting"
    );
    let queue = serde_json::json!({
        "current_item": {"streamdetails": {"audio_format": {
            "content_type": "audio/mpeg", "bit_rate": 320000
        }}}
    });
    assert_eq!(
        local_audio_status_line("reconnecting", "Audio proxy connection failed", &queue),
        "Local audio · reconnecting · connection failed · MP3 320 kbps"
    );
}

#[test]
fn local_audio_line_rejects_controls_and_is_bounded() {
    let unsafe_format = serde_json::json!({
        "current_item": {"media_item": {"metadata": {"audio_format": {
            "content_type": "flac\u{1b}]52;payload\u{7}",
            "bit_rate": 320000
        }}}}
    });
    let line = local_audio_line("failed", &unsafe_format);
    assert_eq!(line, "Local audio · failed");
    assert!(!line.chars().any(char::is_control));
    assert_eq!(
        local_audio_line("failed\u{1b}[2J", &serde_json::Value::Null),
        "Local audio · unknown"
    );

    let tainted_codec = serde_json::json!({
        "current_item": {"media_item": {"metadata": {"audio_format": {
            "content_type": "flac",
            "codec_type": "flac\u{1b}[2J"
        }}}}
    });
    assert_eq!(
        local_audio_line("ready", &tainted_codec),
        "Local audio · ready · FLAC"
    );

    let long_format = serde_json::json!({
        "current_item": {"media_item": {"metadata": {"audio_format": {
            "content_type": "flac".repeat(100),
            "bit_rate": 320000
        }}}}
    });
    assert_eq!(
        local_audio_line("ready", &long_format),
        "Local audio · ready"
    );

    let largest_format = serde_json::json!({
        "current_item": {"media_item": {"metadata": {"audio_format": {
            "content_type": "abcdefghijkl",
            "bit_rate": 10000000,
            "sample_rate": 384000,
            "bit_depth": 64,
            "channels": 2
        }}}}
    });
    let line = local_audio_line("reconnecting", &largest_format);
    assert_eq!(
        line,
        "Local audio · reconnecting · ABCDEFGHIJKL 10000 kbps 384 kHz 64-bit stereo"
    );
    assert!(line.chars().count() <= 80);
}

#[test]
fn a_queue_error_goes_with_its_cause() {
    let none = || Update::Queue("one".into(), Err("Player has no active queue".into()));
    let found = || Update::Queue("one".into(), Ok(Queue::default()));
    let mut app = App {
        connected: true,
        selected_id: Some("one".into()),
        ..Default::default()
    };
    apply(&mut app, none());
    assert_eq!(app.status, "Player has no active queue");
    apply(&mut app, found());
    assert_eq!(app.status, "");

    // Something said since then stays.
    apply(&mut app, none());
    app.status = "Playing next".into();
    apply(&mut app, found());
    assert_eq!(app.status, "Playing next");

    // It is not about the next player either.
    apply(&mut app, none());
    app.players = vec![PlayerView {
        id: "two".into(),
        available: true,
        ..Default::default()
    }];
    app.focus = ma_tui::ui::Focus::Players;
    let enter = crossterm::event::KeyCode::Enter;
    app.key(enter.into());
    assert_eq!(app.selected_id.as_deref(), Some("two"));
    assert_eq!(app.status, "");
}

#[test]
fn players_are_listed_in_an_order_of_their_own() {
    let player = |id: &str, name: &str, available: bool| Player {
        id: id.into(),
        name: name.into(),
        available,
        ..Default::default()
    };
    let mut here = player("wrapped", "Zed's computer", true);
    here.details = serde_json::json!({"output_protocols": [{"output_protocol_id": "own"}]});
    let mut listed = vec![
        player("4", "office", true),
        player("1", "Attic", false),
        player("3", "Étage", true),
        here,
        player("5", "Patio", true),
        player("2", "Den", true),
    ];
    let mut app = App {
        local_endpoint: Some("own".into()),
        ..Default::default()
    };
    let names = |app: &App| -> Vec<String> { app.players.iter().map(|p| p.name.clone()).collect() };
    apply(&mut app, Update::Players(listed.clone()));
    let order = ["Zed's computer", "Den", "Étage", "office", "Patio", "Attic"];
    assert_eq!(names(&app), order);

    // However the server lists them, and whatever starts to play.
    app.player_cursor = 3;
    listed.reverse();
    listed[0].state = "playing".into();
    apply(&mut app, Update::Players(listed.clone()));
    assert_eq!(names(&app), order);

    // The highlight stays on its player when one before it goes.
    listed.retain(|p| p.id != "2");
    apply(&mut app, Update::Players(listed));
    assert_eq!(app.players[app.player_cursor].name, "office");
}

#[test]
fn local_audio_hides_brief_reconnects_and_strips_codec_from_trouble_status() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let mut app = App {
        key_hints: false,
        audio_status: "Local audio · connected · FLAC".into(),
        status: "Connected".into(),
        ..Default::default()
    };
    assert!(!app.local_audio("Local audio · reconnecting · FLAC".into(), start));
    assert_eq!(app.audio_status, "Local audio · connected · FLAC");
    assert!(app.local_audio(
        "Local audio · reconnecting · FLAC".into(),
        start + Duration::from_secs(2)
    ));
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 24)).unwrap();
    terminal
        .draw(|frame| ma_tui::ui::draw(frame, &mut app))
        .unwrap();
    let rendered: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(
        rendered.contains("Local audio · reconnecting · Connected"),
        "{rendered}"
    );
    assert!(!rendered.contains("FLAC"), "{rendered}");
    assert!(app.local_audio(
        "Local audio · connected · FLAC".into(),
        start + Duration::from_secs(3)
    ));
    assert!(app.audio_lost.is_none());
}

#[test]
fn a_command_is_only_mentioned_when_its_answer_is_slow() {
    use ma_tui::presentation::sent;
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let after = |millis| start + Duration::from_millis(millis);
    let mut app = App {
        connected: true,
        status: "Command failed (not retried): timeout".into(),
        ..Default::default()
    };
    // A quick answer leaves nothing behind, not even the last error.
    sent(&mut app, &Action::Toggle, start);
    assert!(!app.expire_notice(after(500)));
    assert!(app.status.is_empty());
    apply(&mut app, Update::Notice(String::new()));
    assert!(!app.expire_notice(after(5000)));
    assert!(app.status.is_empty());

    sent(&mut app, &Action::Toggle, start);
    assert!(app.expire_notice(after(1000)));
    assert_eq!(app.status, "Command pending…");
    apply(&mut app, Update::Notice(String::new()));
    assert!(app.status.is_empty());

    // The state is the only answer to a refresh.
    sent(&mut app, &Action::Refresh, start);
    assert!(!app.expire_notice(after(5000)));

    app.connected = false;
    app.status = "Disconnected · data stale".into();
    sent(&mut app, &Action::Toggle, start);
    app.expire_notice(after(5000));
    assert_eq!(app.status, "Disconnected · data stale");
}

#[test]
fn quality_names_what_matters_for_the_kind_of_file() {
    let quality = |format: serde_json::Value| {
        let queue = serde_json::json!({
            "current_item": {"streamdetails": {"audio_format": format}}
        });
        let mut parts = ma_tui::presentation::quality(&queue, None);
        assert!(parts.len() < 2);
        parts.pop()
    };
    // As Music Assistant sends them: kbps, and a bit depth for every file.
    for (codec, kbps, rate, depth, channels, expected) in [
        ("flac", 2304, 96000, 24, 2, "FLAC 96 kHz 24-bit"),
        ("mp3", 320, 44100, 16, 2, "MP3 320 kbps 44.1 kHz"),
        ("ogg", 0, 44100, 16, 2, "OGG 44.1 kHz"),
        ("aac", 256000, 48000, 16, 1, "AAC 256 kbps 48 kHz mono"),
        ("flac", 0, 48000, 16, 6, "FLAC 48 kHz 16-bit 6ch"),
        ("s24le", 0, 48000, 24, 2, "PCM 48 kHz 24-bit"),
    ] {
        let format = serde_json::json!({
            "content_type": codec, "codec_type": "?", "bit_rate": kbps,
            "sample_rate": rate, "bit_depth": depth, "channels": channels
        });
        assert_eq!(quality(format).as_deref(), Some(expected));
    }
    assert_eq!(quality(serde_json::json!({"content_type": "?"})), None);
    assert_eq!(quality(serde_json::Value::Null), None);
}

#[test]
fn quality_says_what_becomes_of_the_file_for_the_player() {
    use serde_json::json;
    let flac = |rate, depth| {
        json!({"content_type": "flac", "codec_type": "?", "sample_rate": rate,
            "bit_depth": depth, "channels": 2, "bit_rate": 0})
    };
    let plain = json!({"normalization": null, "playback_speed": 1.0, "crossfade_mode": "disabled"});
    let output = |ids: &[&str], format, bit_perfect: Option<bool>, dsp| {
        json!({"player_ids": ids, "output_format": format, "dsp": dsp,
            "fidelity": {"quality": "lossless", "bit_perfect": bit_perfect}})
    };
    let shown = |queue, outputs, player| {
        ma_tui::presentation::quality(
            &json!({"current_item": {"streamdetails": {"audio_format": flac(96000, 24),
                "audio_processing": {"queue_processing": queue, "outputs": outputs}}}}),
            player,
        )
        .concat()
    };
    let no_dsp = json!({"state": "disabled", "filters": []});
    let same = output(&["one"], flac(96000, 24), Some(true), no_dsp.clone());
    assert_eq!(
        shown(plain.clone(), json!([same]), Some("one")),
        "FLAC 96 kHz 24-bit · bit-perfect"
    );
    let less = output(&["two"], flac(48000, 16), Some(false), no_dsp.clone());
    let converted = "FLAC 96 kHz 24-bit → FLAC 48 kHz 16-bit";
    let both = json!([same, less]);
    assert_eq!(shown(plain.clone(), both.clone(), Some("two")), converted);
    // Not known which of them it is.
    for player in [None, Some("group")] {
        assert_eq!(
            shown(plain.clone(), both.clone(), player),
            "FLAC 96 kHz 24-bit"
        );
    }
    // One output is what everyone gets, whoever is named for it.
    assert_eq!(
        shown(plain.clone(), json!([less]), Some("group")),
        converted
    );

    let busy = json!({"normalization": {"mode": "measurement_only", "applied_gain_db": -4.5},
        "playback_speed": 1.5, "crossfade_mode": "smart_crossfade"});
    let equalized = json!({"state": "enabled", "filters": [{"type": "tone_control"}]});
    let altered = output(&["one"], flac(96000, 24), Some(false), equalized);
    assert_eq!(
        shown(busy, json!([altered]), Some("one")),
        "FLAC 96 kHz 24-bit · levelled, DSP, crossfade, 1.5×"
    );
    // What the source did itself, and a gain of nothing, are not changes.
    let source = json!({"normalization": {"mode": "source"}, "crossfade_mode": "source"});
    let zero = json!({"normalization": {"mode": "fixed_gain", "applied_gain_db": 0.0}});
    for queue in [source, zero, json!(null)] {
        let unknown = output(&["one"], json!(null), None, no_dsp.clone());
        assert_eq!(
            shown(queue, json!([unknown]), Some("one")),
            "FLAC 96 kHz 24-bit"
        );
    }
}
