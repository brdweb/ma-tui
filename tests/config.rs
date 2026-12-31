use ma_tui::config;

#[test]
fn parses_server_without_storing_a_token() {
    let cfg =
        config::Config::parse("server = 'https://ma.example:8095'\nplayer_id = 'ma-tui-test'\n")
            .unwrap();
    assert_eq!(cfg.server, "https://ma.example:8095");
    assert_eq!(cfg.player_id, "ma-tui-test");
    assert!(!cfg.local_playback);
    assert_eq!(cfg.volume, 50);
    assert_eq!(cfg.output_buffer_frames, None);
    assert_eq!(config::Config::default().output_buffer_frames, None);
    assert!(cfg.mpris);
    assert!(!cfg.notifications);
    let saved = toml::to_string_pretty(&cfg).unwrap();
    assert!(!saved.contains("output_buffer_frames"));
    assert_eq!(
        config::Config::parse(&saved).unwrap().output_buffer_frames,
        None,
        "saving an existing config leaves output buffering at the backend default"
    );
}

#[test]
fn rejects_unsafe_server_urls_and_empty_identity() {
    for server in [
        "ftp://host",
        "http://user:password@host",
        "http://host/?token=secret",
        "http://host/#secret",
    ] {
        assert!(
            config::Config::parse(&format!("server = '{server}'\nplayer_id = 'test'\n")).is_err()
        );
    }
    assert!(config::Config::parse("player_id = ''").is_err());
}

#[test]
fn loading_a_config_must_not_generate_a_new_player_identity() {
    assert!(config::Config::parse("server = 'http://localhost:8095'").is_err());
}

#[test]
fn explicit_output_buffer_frames_accept_supported_bounds_and_round_trip() {
    for frames in [256, 1024, 2048, 8192] {
        let cfg = config::Config::parse(&format!(
            "player_id = 'test'\noutput_buffer_frames = {frames}\n"
        ))
        .unwrap();
        assert_eq!(cfg.output_buffer_frames, Some(frames));
        let saved = toml::to_string_pretty(&cfg).unwrap();
        assert_eq!(
            config::Config::parse(&saved).unwrap().output_buffer_frames,
            Some(frames),
            "saving settings preserves the advanced buffer setting"
        );
    }
}

#[test]
fn invalid_output_buffer_frames_are_rejected() {
    for frames in ["0", "255", "8193", "4294967295", "-1", "1024.5"] {
        assert!(
            config::Config::parse(&format!(
                "player_id = 'test'\noutput_buffer_frames = {frames}\n"
            ))
            .is_err(),
            "invalid buffer size {frames} should not reach the audio backend"
        );
    }
}

#[test]
fn key_hints_are_shown_unless_turned_off() {
    assert!(
        config::Config::parse("player_id = 'test'")
            .unwrap()
            .key_hints
    );
    let cfg = config::Config::parse("player_id = 'test'\nkey_hints = false").unwrap();
    let saved = toml::to_string_pretty(&cfg).unwrap();
    assert!(!config::Config::parse(&saved).unwrap().key_hints);
}

#[test]
fn album_art_kitty_round_trips() {
    let cfg = config::Config::parse("player_id = 'test'\nalbum_art = 'kitty'").unwrap();
    assert_eq!(cfg.album_art, config::AlbumArt::Kitty);
    let saved = toml::to_string_pretty(&cfg).unwrap();
    assert_eq!(
        config::Config::parse(&saved).unwrap().album_art,
        config::AlbumArt::Kitty
    );
}

#[test]
fn track_action_opens_the_menu_unless_set() {
    use config::TrackAction;
    let parse = |text: &str| config::Config::parse(&format!("player_id = 'test'\n{text}"));
    assert_eq!(parse("").unwrap().track_action, TrackAction::Menu);
    for (name, action) in [
        ("menu", TrackAction::Menu),
        ("play", TrackAction::Play),
        ("play_from_here", TrackAction::PlayFromHere),
        ("play_next", TrackAction::PlayNext),
        ("add_to_queue", TrackAction::AddToQueue),
    ] {
        let cfg = parse(&format!("track_action = '{name}'")).unwrap();
        assert_eq!(cfg.track_action, action);
        let saved = toml::to_string_pretty(&cfg).unwrap();
        assert_eq!(config::Config::parse(&saved).unwrap().track_action, action);
    }
    assert!(parse("track_action = 'other'").is_err());
}

#[test]
fn spectrum_off_round_trips() {
    let cfg = config::Config::parse("player_id = 'test'\nspectrum = 'off'").unwrap();
    assert_eq!(cfg.spectrum, config::Spectrum::Off);
    let saved = toml::to_string_pretty(&cfg).unwrap();
    assert_eq!(
        config::Config::parse(&saved).unwrap().spectrum,
        config::Spectrum::Off
    );
}

#[test]
fn confirm_quit_and_library_hidden_round_trip() {
    use config::LibraryEntry;
    let defaults = config::Config::parse("player_id = 'test'").unwrap();
    assert!(!defaults.confirm_quit);
    assert!(defaults.library_hidden.is_empty());
    let cfg = config::Config::parse(
        "player_id = 'test'\nconfirm_quit = true\nlibrary_hidden = ['audiobooks', 'favorite_radio']",
    )
    .unwrap();
    assert!(cfg.confirm_quit);
    assert_eq!(
        cfg.library_hidden,
        [LibraryEntry::Audiobooks, LibraryEntry::FavoriteRadio]
    );
    let saved = toml::to_string_pretty(&cfg).unwrap();
    let parsed = config::Config::parse(&saved).unwrap();
    assert!(parsed.confirm_quit);
    assert_eq!(parsed.library_hidden, cfg.library_hidden);
    assert!(config::Config::parse("player_id = 'test'\nlibrary_hidden = ['nonsense']").is_err());
}

#[test]
fn braille_seek_bar_and_player_buttons_default_off_and_round_trip() {
    let defaults = config::Config::parse("player_id = 'test'").unwrap();
    assert!(!defaults.braille_seek_bar);
    assert!(!defaults.player_buttons);
    let cfg =
        config::Config::parse("player_id = 'test'\nbraille_seek_bar = true\nplayer_buttons = true")
            .unwrap();
    assert!(cfg.braille_seek_bar);
    assert!(cfg.player_buttons);
    let saved = toml::to_string_pretty(&cfg).unwrap();
    let parsed = config::Config::parse(&saved).unwrap();
    assert!(parsed.braille_seek_bar);
    assert!(parsed.player_buttons);
}

#[test]
fn audio_details_defaults_on_and_round_trips() {
    let defaults = config::Config::parse("player_id = 'test'").unwrap();
    assert!(defaults.audio_details);
    let cfg = config::Config::parse("player_id = 'test'\naudio_details = false").unwrap();
    assert!(!cfg.audio_details);
    let saved = toml::to_string_pretty(&cfg).unwrap();
    assert!(!config::Config::parse(&saved).unwrap().audio_details);
}

#[test]
fn source_defaults_to_column_and_round_trips() {
    use config::Source;
    let defaults = config::Config::parse("player_id = 'test'").unwrap();
    assert_eq!(defaults.source, Source::Column);
    for (name, expected) in [
        ("column", Source::Column),
        ("code", Source::Code),
        ("off", Source::Off),
    ] {
        let cfg = config::Config::parse(&format!("player_id = 'test'\nsource = '{name}'")).unwrap();
        assert_eq!(cfg.source, expected);
        let saved = toml::to_string_pretty(&cfg).unwrap();
        assert_eq!(config::Config::parse(&saved).unwrap().source, expected);
    }
    assert!(config::Config::parse("player_id = 'test'\nsource = 'other'").is_err());
}

#[test]
fn custom_layout_round_trips_and_validates() {
    use ma_tui::layout::{LayoutNode, PaneKind};
    let mut tree = LayoutNode::classic();
    assert!(tree.swap(PaneKind::Players, PaneKind::Queue));
    let mut cfg = config::Config::parse("player_id = 'test'").unwrap();
    cfg.layout = config::Layout::Custom;
    cfg.custom_layout = Some(tree.clone());
    let saved = toml::to_string_pretty(&cfg).unwrap();
    let parsed = config::Config::parse(&saved).unwrap();
    assert_eq!(parsed.layout, config::Layout::Custom);
    assert_eq!(parsed.custom_layout, Some(tree));

    // Missing browser pane is rejected.
    let invalid =
        "player_id = 'test'\nlayout = 'custom'\n[custom_layout]\ntype = 'pane'\npane = 'queue'\n";
    assert!(config::Config::parse(invalid).is_err());
}

#[test]
fn modal_popups_defaults_on_and_round_trips() {
    let defaults = config::Config::parse("player_id = 'test'").unwrap();
    assert!(defaults.modal_popups);
    let off = config::Config::parse("player_id = 'test'\nmodal_popups = false").unwrap();
    assert!(!off.modal_popups);
    let saved = toml::to_string_pretty(&off).unwrap();
    assert!(!config::Config::parse(&saved).unwrap().modal_popups);
}

#[test]
fn custom_keys_round_trip_and_validate() {
    use ma_tui::keys::{Key, Shortcut};
    let defaults = config::Config::parse("player_id = 'test'").unwrap();
    assert!(defaults.keys.is_default());
    assert!(!toml::to_string_pretty(&defaults)
        .unwrap()
        .contains("[keys]"));

    let cfg = config::Config::parse(
        "player_id = 'test'\n[keys]\nquit = ['Alt-q']\nplay_pause = ['Space', 'k']\n",
    )
    .unwrap();
    assert_eq!(
        cfg.keys.keys(Shortcut::Quit),
        vec![Key::try_from("Alt-q".to_owned()).unwrap()]
    );
    // Taking `k` for play_pause removes it from Up's defaults.
    assert!(cfg.keys.keys(Shortcut::Up).is_empty());
    let saved = toml::to_string_pretty(&cfg).unwrap();
    assert_eq!(config::Config::parse(&saved).unwrap().keys, cfg.keys);

    // Reserved keys, duplicate keys, and removing settings' key are rejected.
    assert!(config::Config::parse("player_id = 'test'\n[keys]\nquit = ['Ctrl-C']\n").is_err());
    assert!(
        config::Config::parse("player_id = 'test'\n[keys]\nquit = ['x']\nmute = ['x']\n").is_err()
    );
    assert!(config::Config::parse("player_id = 'test'\n[keys]\nsettings = []\n").is_err());
}

#[test]
fn check_updates_defaults_on_and_round_trips() {
    let defaults = config::Config::parse("player_id = 'test'").unwrap();
    assert!(defaults.check_updates);
    let off = config::Config::parse("player_id = 'test'\ncheck_updates = false").unwrap();
    assert!(!off.check_updates);
    let saved = toml::to_string_pretty(&off).unwrap();
    assert!(!config::Config::parse(&saved).unwrap().check_updates);
}
