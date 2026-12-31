use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ma_tui::{
    config::Config,
    settings::Settings,
    theme::{self, Palette},
    ui::{Action, App},
};
use ratatui::style::Color;

#[test]
fn palette_tracks_replaced_directory_and_keeps_last_valid_colors() {
    let dir = std::env::temp_dir().join(format!("ma-tui-theme-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("colors.toml");
    std::fs::write(
        &path,
        "background='#010203'\nforeground='#eeeeee'\naccent='#ff0000'",
    )
    .unwrap();
    let mut palette = Palette::default();
    theme::reload(&mut palette, std::slice::from_ref(&path));
    assert_eq!(palette.background, Color::Rgb(1, 2, 3));
    let replacement = dir.join("next.toml");
    std::fs::write(
        &replacement,
        "background='#ffffff'\nforeground='#111111'\naccent='#0000ff'",
    )
    .unwrap();
    std::fs::rename(replacement, &path).unwrap();
    theme::reload(&mut palette, std::slice::from_ref(&path));
    assert_eq!(palette.background, Color::Rgb(255, 255, 255));
    assert_eq!(palette.accent, Color::Rgb(0, 0, 255));
    let last = palette;
    std::fs::write(&path, "background = 'incomplete").unwrap();
    theme::reload(&mut palette, std::slice::from_ref(&path));
    assert_eq!(palette, last);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_masks_credentials_and_never_dispatches_playback_shortcuts() {
    let mut app = App {
        settings: Some(Settings::new(Config::default())),
        ..Default::default()
    };
    app.settings.as_mut().unwrap().field = 2;
    for c in "quiet secret +np".chars() {
        assert_eq!(
            app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)),
            Action::None
        );
    }
    for size in [(110, 30), (50, 16), (1, 1)] {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(size.0, size.1)).unwrap();
        terminal.draw(|f| ma_tui::ui::draw(f, &mut app)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(!text.contains("quiet secret"));
    }
    assert_eq!(app.settings.as_ref().unwrap().password, "quiet secret +np");
    app.settings.as_mut().unwrap().field = 10;
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        Action::SaveSettings
    );
}

#[test]
fn settings_toggles_and_saves_key_hints() {
    let mut app = App {
        settings: Some(Settings::new(Config::default())),
        ..Default::default()
    };
    let render = |app: &mut App, width: u16, height: u16| -> String {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| ma_tui::ui::draw(f, app)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect()
    };

    assert!(app.settings.as_ref().unwrap().config.key_hints);
    assert!(render(&mut app, 110, 30).contains("Show key hints: Yes"));
    assert!(render(&mut app, 50, 16).contains("Show key hints: Yes"));

    app.settings.as_mut().unwrap().field = 7;
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE)),
        Action::None
    );
    assert!(!app.settings.as_ref().unwrap().config.key_hints);
    assert!(render(&mut app, 110, 30).contains("Show key hints: No"));
    assert!(render(&mut app, 50, 16).contains("Show key hints: No"));

    // Left and Right also toggle, matching the local speaker toggle.
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE)),
        Action::None
    );
    assert!(app.settings.as_ref().unwrap().config.key_hints);
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE)),
        Action::None
    );
    assert!(!app.settings.as_ref().unwrap().config.key_hints);

    let dir = std::env::temp_dir().join(format!("ma-tui-key-hints-{}", uuid::Uuid::new_v4()));
    let path = dir.join("config.toml");
    app.settings.as_ref().unwrap().config.save(&path).unwrap();
    let saved = Config::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(!saved.key_hints);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn paste_stays_in_active_field_and_rejects_oversized_input_without_truncation() {
    let mut app = App {
        settings: Some(Settings::new(Config::default())),
        ..Default::default()
    };
    app.settings.as_mut().unwrap().config.server.clear();
    let url = format!("https://ma.example/{}/", "long-prefix/".repeat(40));
    app.paste(&format!("{url}\r\n\t"));
    let settings = app.settings.as_ref().unwrap();
    assert_eq!(settings.config.server, url);
    assert_eq!(settings.field, 0);
    app.settings.as_mut().unwrap().field = 3;
    app.paste("fixture-secret\r\n");
    assert_eq!(app.settings.as_ref().unwrap().token, "fixture-secret");
    app.paste(&"x".repeat(4096));
    assert_eq!(app.settings.as_ref().unwrap().token, "fixture-secret");
    app.settings.as_mut().unwrap().busy = true;
    app.paste("ignored");
    assert_eq!(app.settings.as_ref().unwrap().token, "fixture-secret");
    app.settings = None;
    app.paste("q\n np+-");
    assert!(!app.editing);
    assert!(app.query.is_empty());
    app.editing = true;
    app.paste("quiet café\r\n");
    assert_eq!(app.query, "quiet café");
    app.paste(&"é".repeat(256));
    assert_eq!(app.query, "quiet café");
}

#[test]
fn saving_settings_preserves_identity_and_private_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("ma-tui-settings-{}", uuid::Uuid::new_v4()));
    let path = dir.join("config.toml");
    let mut config = Config::default();
    config.save(&path).unwrap();
    config.player_name = "Laptop".into();
    config.save(&path).unwrap();
    let saved = Config::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(config.player_id, saved.player_id);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(saved.player_name, "Laptop");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_change_and_save_the_layout() {
    use ma_tui::config::Layout;
    let mut app = App {
        settings: Some(Settings::new(Config::default())),
        ..App::default()
    };
    let layout = |app: &App| app.settings.as_ref().unwrap().config.layout;
    assert_eq!(layout(&app), Layout::Classic, "the default");
    app.settings.as_mut().unwrap().field = 8;
    for (key, expected) in [
        (KeyCode::Char(' '), Layout::Panes),
        (KeyCode::Right, Layout::Classic),
        (KeyCode::Left, Layout::Panes),
    ] {
        let action = app.key(KeyEvent::new(key, KeyModifiers::NONE));
        assert_eq!(action, Action::None);
        assert_eq!(layout(&app), expected);
    }
    // The smallest window still shows the whole form.
    for (width, height) in [(50, 16), (110, 30)] {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| ma_tui::ui::draw(frame, &mut app))
            .unwrap();
        let cells = &terminal.backend().buffer().content;
        let screen: String = cells.iter().map(|cell| cell.symbol()).collect();
        assert!(screen.contains("Layout: Panes") && screen.contains("[ Test connection"));
    }
    let text = toml::to_string(&app.settings.as_ref().unwrap().config).unwrap();
    assert_eq!(Config::parse(&text).unwrap().layout, Layout::Panes);
}

#[test]
fn the_mouse_is_off_until_it_is_turned_on_in_the_settings() {
    assert!(!App::default().mouse.enabled);
    let mut app = App {
        settings: Some(Settings::new(Config::default())),
        ..App::default()
    };
    let mouse = |app: &App| app.settings.as_ref().unwrap().config.mouse;
    assert!(!mouse(&app), "the default");
    app.settings.as_mut().unwrap().field = 9;
    for (key, expected) in [
        (KeyCode::Char(' '), true),
        (KeyCode::Right, false),
        (KeyCode::Left, true),
    ] {
        let action = app.key(KeyEvent::new(key, KeyModifiers::NONE));
        assert_eq!(action, Action::None);
        assert_eq!(mouse(&app), expected);
    }
    let text = toml::to_string(&app.settings.as_ref().unwrap().config).unwrap();
    assert!(Config::parse(&text).unwrap().mouse);
}
