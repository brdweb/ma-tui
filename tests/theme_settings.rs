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
    app.settings.as_mut().unwrap().field = ma_tui::settings::PASSWORD;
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
    app.settings.as_mut().unwrap().field = ma_tui::settings::SAVE;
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
    assert!(render(&mut app, 110, 30).contains("Key hints"));
    assert!(render(&mut app, 110, 30).contains("‹ on ›"));

    app.settings.as_mut().unwrap().field = ma_tui::settings::HINTS;
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE)),
        Action::None
    );
    assert!(!app.settings.as_ref().unwrap().config.key_hints);
    assert!(render(&mut app, 110, 30).contains("‹ off ›"));
    assert!(render(&mut app, 50, 16).contains("‹ off ›"));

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
    assert_eq!(settings.field, ma_tui::settings::SERVER);
    app.settings.as_mut().unwrap().field = ma_tui::settings::TOKEN;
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
    app.settings.as_mut().unwrap().field = ma_tui::settings::ARRANGEMENT;
    for (key, expected) in [
        (KeyCode::Char(' '), Layout::Panes),
        (KeyCode::Right, Layout::Classic),
        (KeyCode::Left, Layout::Panes),
    ] {
        let action = app.key(KeyEvent::new(key, KeyModifiers::NONE));
        assert_eq!(action, Action::None);
        assert_eq!(layout(&app), expected);
    }
    // The smallest window still shows the selected field and the save button.
    for (width, height) in [(50, 16), (110, 30)] {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| ma_tui::ui::draw(frame, &mut app))
            .unwrap();
        let cells = &terminal.backend().buffer().content;
        let screen: String = cells.iter().map(|cell| cell.symbol()).collect();
        assert!(screen.contains("Layout") && screen.contains("panes"));
        assert!(screen.contains("[ Test connection and save ]"));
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
    app.settings.as_mut().unwrap().field = ma_tui::settings::MOUSE;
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

#[test]
fn braille_seek_bar_and_player_buttons_toggle_in_settings_and_apply_to_app() {
    let mut app = App {
        settings: Some(Settings::new(Config::default())),
        ..App::default()
    };
    assert!(!app.braille_seek_bar && !app.player_buttons);
    for (field, get) in [
        (
            ma_tui::settings::BRAILLE_SEEK_BAR,
            (|c: &Config| c.braille_seek_bar) as fn(&Config) -> bool,
        ),
        (ma_tui::settings::PLAYER_BUTTONS, |c: &Config| {
            c.player_buttons
        }),
    ] {
        app.settings.as_mut().unwrap().field = field;
        assert!(!get(&app.settings.as_ref().unwrap().config));
        app.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
        assert!(get(&app.settings.as_ref().unwrap().config));
    }
    let config = app.settings.as_ref().unwrap().config.clone();
    let parsed = Config::parse(&toml::to_string(&config).unwrap()).unwrap();
    assert!(parsed.braille_seek_bar && parsed.player_buttons);
    ma_tui::settings::show(&mut app, &parsed);
    assert!(app.braille_seek_bar && app.player_buttons);

    app.settings.as_mut().unwrap().field = ma_tui::settings::AUDIO_DETAILS;
    assert!(app.settings.as_ref().unwrap().config.audio_details);
    app.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
    assert!(!app.settings.as_ref().unwrap().config.audio_details);
    let parsed =
        Config::parse(&toml::to_string(&app.settings.as_ref().unwrap().config).unwrap()).unwrap();
    assert!(!parsed.audio_details);
    ma_tui::settings::show(&mut app, &parsed);
    assert!(!app.audio_details);
}

fn screen(app: &mut App, width: u16, height: u16) -> Vec<String> {
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| ma_tui::ui::draw(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect()
}

fn with_login() -> App {
    let config = Config::default();
    let mut settings = Settings::new(config.clone());
    settings.saved = Some(config.server);
    App {
        settings: Some(settings),
        ..Default::default()
    }
}

#[test]
fn a_saved_login_is_kept_until_something_about_it_changes() {
    use ma_tui::settings::{NAME, PASSWORD, SERVER, TOKEN, USERNAME};
    let mut app = with_login();
    let shown = screen(&mut app, 110, 24).join("\n");
    assert!(shown.contains("keep current token") && shown.contains("[ Save ]"));
    for field in [SERVER, USERNAME, PASSWORD, TOKEN] {
        app.settings.as_mut().unwrap().field = field;
        app.paste("x");
        let shown = screen(&mut app, 110, 24).join("\n");
        assert!(!shown.contains("keep current token"), "{field}");
        assert!(shown.contains("[ Test connection and save ]"), "{field}");
        app.key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert!(app.settings.as_ref().unwrap().keeps_login(), "{field}");
    }
    app.settings.as_mut().unwrap().field = NAME;
    app.paste("x");
    assert!(app.settings.as_ref().unwrap().keeps_login());
    // Nothing to keep the first time.
    app.settings.as_mut().unwrap().saved = None;
    assert!(!screen(&mut app, 110, 24)
        .join("\n")
        .contains("keep current"));
}

#[test]
fn every_field_can_be_reached_and_seen_at_any_size() {
    for (width, height) in [(110, 30), (100, 18), (99, 40), (60, 20), (50, 16)] {
        let mut app = with_login();
        for label in [
            "Server URL",
            "Username",
            "Password",
            "Profile token",
            "Speaker name",
            "Use as a speaker",
            "Audio output",
            "Startup volume",
            "Remember volume",
            "Stream format",
            "Enter/double-click",
            "Media keys",
            "Notifications",
            "Audio details",
            "Layout",
            "Album art",
            "Spectrum",
            "Music source",
            "Braille seek bar",
            "Player buttons",
            "Key hints",
            "Mouse",
            "Ask before quitting",
            "Modal popups",
            "Check for updates",
            "Continue listening",
            "Unplayed podcasts",
            "Recently added",
            "Recently played",
            "] Playlists",
            "] Albums",
            "] Artists",
            "] Tracks",
            "] Radio",
            "] Podcasts",
            "] Audiobooks",
            "Favorite tracks",
            "Favorite albums",
            "Favorite artists",
            "Favorite playlists",
            "Favorite radio",
            "Browse providers",
            "Background",
            "Foreground",
            "Accent",
            "Secondary",
            "Selection",
            "[ Save ]",
        ] {
            let shown = screen(&mut app, width, height).join("\n");
            assert!(shown.contains(label), "{label} {width}x{height}\n{shown}");
            app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        }
        assert_eq!(app.settings.as_ref().unwrap().field, 0);
    }
}

#[test]
fn choices_change_with_the_arrows_and_the_mouse() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use ma_tui::{config::AlbumArt, settings};
    let mut app = with_login();
    let send = |app: &mut App, row: &str, text: &str, kind| {
        let rows = screen(app, 110, 24);
        let (y, line) = rows
            .iter()
            .enumerate()
            .find(|(_, line)| line.contains(row))
            .unwrap();
        let from = line.find(row).unwrap();
        let byte = from + line[from..].find(text).unwrap();
        ma_tui::mouse::event(
            app,
            MouseEvent {
                kind,
                column: line[..byte].chars().count() as u16,
                row: y as u16,
                modifiers: KeyModifiers::NONE,
            },
        )
    };
    let click = MouseEventKind::Down(MouseButton::Left);
    let art = |app: &App| app.settings.as_ref().unwrap().config.album_art;
    let volume = |app: &App| app.settings.as_ref().unwrap().config.volume;
    // The label only selects; the value and its arrows change it.
    send(&mut app, "Album art", "Album", click);
    assert_eq!(app.settings.as_ref().unwrap().field, settings::ART);
    assert_eq!(art(&app), AlbumArt::Auto);
    send(&mut app, "Album art", "automatic", click);
    assert_eq!(art(&app), AlbumArt::Kitty);
    send(&mut app, "Album art", "‹", click);
    send(&mut app, "Album art", "‹", click);
    assert_eq!(art(&app), AlbumArt::Off);
    app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    assert_eq!(art(&app), AlbumArt::Auto);
    // The wheel only changes what is selected.
    let up = MouseEventKind::ScrollUp;
    assert!(send(&mut app, "Startup volume", "50%", up).is_none());
    app.settings.as_mut().unwrap().field = settings::VOLUME;
    send(&mut app, "Startup volume", "50%", up);
    assert_eq!(volume(&app), 55);
    for _ in 0..20 {
        app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    }
    assert_eq!(volume(&app), 100);
    assert!(send(&mut app, "[ Save ]", "Save", click) == Some(Action::SaveSettings));
    app.settings.as_mut().unwrap().busy = true;
    assert!(send(&mut app, "[ Save ]", "Save", click).is_none());
    assert!(send(&mut app, "[ Cancel ]", "Cancel", click) == Some(Action::CloseSettings));
}

#[test]
fn tab_goes_from_panel_to_panel_and_the_arrows_from_field_to_field() {
    use ma_tui::settings::{
        ARRANGEMENT, COLORS, FORMAT, LIBRARY, NAME, PASSWORD, SAVE, SERVER, TRACK, USERNAME,
    };
    let mut app = with_login();
    let mut press = |code| {
        app.key(KeyEvent::new(code, KeyModifiers::NONE));
        app.settings.as_ref().unwrap().field
    };
    for expected in [NAME, TRACK, ARRANGEMENT, LIBRARY, COLORS, SAVE, SERVER] {
        assert_eq!(press(KeyCode::Tab), expected);
    }
    for expected in [SAVE, COLORS, LIBRARY, ARRANGEMENT, TRACK, NAME, SERVER] {
        assert_eq!(press(KeyCode::BackTab), expected);
    }
    assert_eq!(press(KeyCode::Down), USERNAME);
    assert_eq!(press(KeyCode::Down), PASSWORD);
    // From the middle of one it leads to the start of the next or the last.
    assert_eq!(press(KeyCode::Tab), NAME);
    assert_eq!(press(KeyCode::Up), NAME - 1);
    assert_eq!(press(KeyCode::BackTab), SAVE);
    assert_eq!(press(KeyCode::BackTab), COLORS);
    assert_eq!(press(KeyCode::BackTab), LIBRARY);
    assert_eq!(press(KeyCode::BackTab), ARRANGEMENT);
    assert_eq!(press(KeyCode::BackTab), TRACK);
    assert_eq!(press(KeyCode::Up), FORMAT);
    assert_eq!(press(KeyCode::Tab), TRACK);
}

#[test]
fn library_entries_can_be_left_out() {
    use ma_tui::{
        config::LibraryEntry::{self, *},
        music::Target,
        settings::{show, LIBRARY},
    };
    let titles = |app: &App| -> Vec<String> {
        let home = std::iter::once(&app.music.page).chain(&app.music.history);
        let home = home.into_iter().find(|p| p.target == Target::Home).unwrap();
        home.items.iter().map(|item| item.title.clone()).collect()
    };
    let mut app = with_login();
    assert_eq!(titles(&app).len(), LibraryEntry::ALL.len());
    // The third field is "Recently added", and Space goes both ways.
    app.settings.as_mut().unwrap().field = LIBRARY + 2;
    let space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE);
    let hidden = |app: &App| app.settings.as_ref().unwrap().config.library_hidden.clone();
    assert!(screen(&mut app, 110, 40)
        .join("\n")
        .contains("[x] Recently added"));
    app.key(space);
    assert_eq!(hidden(&app), [RecentlyAdded]);
    assert!(screen(&mut app, 110, 40)
        .join("\n")
        .contains("[ ] Recently added"));
    app.key(space);
    assert!(hidden(&app).is_empty());

    // The names in the file are those of the entries.
    let text = "player_id = \"one\"\nlibrary_hidden = [\"recently_added\", \"audiobooks\", \"music_providers\"]";
    let mut config = Config::parse(text).unwrap();
    assert!(Config::parse("player_id = \"one\"\nlibrary_hidden = [\"nonsense\"]").is_err());
    app.settings = None;
    app.music.page.cursor = 4;
    show(&mut app, &config);
    let left = titles(&app);
    assert_eq!(left.len(), LibraryEntry::ALL.len() - 3);
    for gone in ["Recently added", "Audiobooks", "Browse music providers"] {
        assert!(!left.iter().any(|title| title == gone), "{gone}");
    }
    assert_eq!(left[app.music.page.cursor], "Playlists");

    // With a page open, which stays, and after reading the library again.
    app.music
        .navigate(Target::RecentlyPlayed, "Recently played".into());
    config.library_hidden = vec![Playlists];
    show(&mut app, &config);
    assert_eq!(app.music.page.target, Target::RecentlyPlayed);
    assert_eq!(titles(&app).len(), LibraryEntry::ALL.len() - 1);
    app.music.back();
    app.music.reload();
    assert!(!titles(&app).contains(&"Playlists".to_owned()));

    // Nothing left is odd, but harmless.
    config.library_hidden = LibraryEntry::ALL.to_vec();
    show(&mut app, &config);
    for layout in [
        ma_tui::config::Layout::Classic,
        ma_tui::config::Layout::Panes,
    ] {
        app.layout = layout;
        screen(&mut app, 110, 30);
        app.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
        app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    }
}

#[test]
fn a_palette_of_our_own_wins_over_omarchy() {
    let home = std::env::temp_dir().join(format!("ma-tui-own-{}", uuid::Uuid::new_v4()));
    let (state, config) = (home.join("state"), home.join("config"));
    let paths = theme::paths_in(&home, &state, &config);
    let write = |dir: std::path::PathBuf, accent: &str| {
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!("background='#010203'\nforeground='#ffffff'\naccent='{accent}'\n");
        std::fs::write(dir.join("colors.toml"), text).unwrap();
    };
    let accent = || {
        let mut palette = theme::Palette::default();
        theme::reload(&mut palette, &paths);
        palette.accent
    };
    write(state.join("omarchy/current/theme"), "#0000ff");
    assert_eq!(accent(), Color::Rgb(0, 0, 255));
    write(config.join("ma-tui"), "#ff0000");
    assert_eq!(accent(), Color::Rgb(255, 0, 0));
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn any_color_can_be_left_to_the_terminal() {
    let all = |value: &str| {
        let keys = [
            "background",
            "foreground",
            "accent",
            "light_foreground",
            "selection",
        ];
        keys.map(|key| format!("{key} = '{value}'\n")).concat()
    };
    for word in ["default", "Transparent", "none", ""] {
        let palette = Palette::parse(&all(word)).unwrap();
        for color in [
            palette.background,
            palette.foreground,
            palette.accent,
            palette.secondary,
            palette.selection,
        ] {
            assert_eq!(color, Color::Reset);
        }
        // What the colours marked can still be told apart.
        assert_ne!(palette.filled(), ratatui::style::Style::default());
        assert_ne!(palette.selected(), ratatui::style::Style::default());
    }
    assert!(Palette::parse(&all("see-through")).is_none());

    // Text on the accent stays readable without a background to write it in.
    let on = |accent: &str| {
        let text = format!("background='default'\nforeground='#ffffff'\naccent='{accent}'\n");
        Palette::parse(&text).unwrap().filled().fg
    };
    assert_eq!(on("#aec6ff"), Some(Color::Black));
    assert_eq!(on("#102060"), Some(Color::White));

    // Nothing paints the background of the screen, and the cursor shows.
    for layout in [
        ma_tui::config::Layout::Classic,
        ma_tui::config::Layout::Panes,
    ] {
        let mut app = App {
            layout,
            focus: ma_tui::ui::Focus::Music,
            palette: Palette::parse(
                "background='default'\nforeground='#ffffff'\naccent='#aec6ff'\nselection='#353535'\n",
            )
            .unwrap(),
            ..Default::default()
        };
        let backend = ratatui::backend::TestBackend::new(120, 34);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| ma_tui::ui::draw(frame, &mut app))
            .unwrap();
        let cells = &terminal.backend().buffer().content;
        let marked = [Color::Rgb(0xae, 0xc6, 0xff), Color::Rgb(0x35, 0x35, 0x35)];
        assert!(cells
            .iter()
            .all(|cell| cell.bg == Color::Reset || marked.contains(&cell.bg)));
        assert!(cells.iter().any(|cell| marked.contains(&cell.bg)));
    }
}

#[tokio::test]
async fn custom_colors_edit_validate_save_and_clear_from_settings() {
    use ma_tui::settings::{Editor, COLOR_ACCENT, COLOR_BACKGROUND};
    use std::os::unix::fs::PermissionsExt;

    let home = std::env::temp_dir().join(format!("ma-tui-colors-{}", uuid::Uuid::new_v4()));
    let (state, config_dir) = (home.join("state"), home.join("config"));
    let paths = theme::paths_in(&home, &state, &config_dir);
    let own = paths[0].clone();
    let omarchy = paths[1].clone();
    let config_path = config_dir.join("ma-tui/config.toml");

    std::fs::create_dir_all(omarchy.parent().unwrap()).unwrap();
    std::fs::write(
        &omarchy,
        "background = '#102030'\nforeground = '#eeeeee'\naccent = '#0055ff'\n",
    )
    .unwrap();

    let cfg = Config::default();
    let mut editor =
        Editor::new(cfg, Some("tok".into()), &config_path).with_theme_paths(paths.clone());
    let mut app = App::default();
    theme::reload(&mut app.palette, &paths);
    assert_eq!(app.palette.background, Color::Rgb(0x10, 0x20, 0x30));

    async fn save_and_wait(editor: &mut Editor, app: &mut App) {
        editor.save(app);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while app.settings.is_some() && std::time::Instant::now() < deadline {
            let (_, saved) = editor.poll(app);
            if saved.is_some() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!(
            "settings save did not complete: {:?}",
            app.settings.as_ref().map(|s| &s.message)
        );
    }

    editor.open(&mut app);
    // Reject invalid values synchronously without writing colors.toml.
    app.settings.as_mut().unwrap().field = COLOR_ACCENT;
    app.paste("not-a-color");
    editor.save(&mut app);
    assert!(!own.exists());
    assert!(!app.settings.as_ref().unwrap().busy);
    assert!(app.settings.as_ref().unwrap().message.contains("#RRGGBB"));

    // Replace with valid partial overrides and verify live swatches.
    app.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    app.paste("#ff8800");
    app.settings.as_mut().unwrap().field = COLOR_BACKGROUND;
    app.paste("default");
    let shown = screen(&mut app, 110, 30).join("\n");
    assert!(shown.contains("░░ default"), "{shown}");
    assert!(shown.contains("██ #ff8800"), "{shown}");

    save_and_wait(&mut editor, &mut app).await;
    assert!(own.exists());
    assert_eq!(
        std::fs::metadata(&own).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(app.palette.background, Color::Reset);
    assert_eq!(app.palette.accent, Color::Rgb(0xff, 0x88, 0x00));
    assert_eq!(app.palette.foreground, Color::Rgb(0xee, 0xee, 0xee));

    // Reopening pre-populates only the overridden fields.
    editor.open(&mut app);
    {
        let colors = &app.settings.as_ref().unwrap().colors;
        assert_eq!(colors.background, "default");
        assert_eq!(colors.accent, "#ff8800");
        assert!(colors.foreground.is_empty());
        assert!(colors.secondary.is_empty());
        assert!(colors.selection.is_empty());
    }

    // Clearing all custom fields removes colors.toml and restores Omarchy.
    for field in [COLOR_BACKGROUND, COLOR_ACCENT] {
        app.settings.as_mut().unwrap().field = field;
        app.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    }
    save_and_wait(&mut editor, &mut app).await;
    assert!(!own.exists());
    assert_eq!(app.palette.background, Color::Rgb(0x10, 0x20, 0x30));
    assert_eq!(app.palette.accent, Color::Rgb(0x00, 0x55, 0xff));

    // Without an Omarchy file, saving blank restores Palette::default().
    std::fs::remove_file(&omarchy).unwrap();
    editor.open(&mut app);
    save_and_wait(&mut editor, &mut app).await;
    assert_eq!(app.palette, Palette::default());

    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn settings_shortcuts_tab_rebinds_adds_removes_and_resets_keys() {
    use ma_tui::keys::{Key, Shortcut};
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

    // Switch to the Shortcuts tab with Ctrl-Right.
    assert_eq!(
        app.key(KeyEvent::new(KeyCode::Right, KeyModifiers::CONTROL)),
        Action::None
    );
    assert_eq!(
        app.settings.as_ref().unwrap().tab,
        ma_tui::settings::SettingsTab::Shortcuts
    );
    assert!(render(&mut app, 110, 30).contains("Shortcuts"));
    assert!(render(&mut app, 50, 16).contains("Shortcuts"));

    // Move to Quit (index 9) and rebind to Alt-q.
    app.settings.as_mut().unwrap().shortcut = Shortcut::Quit as usize;
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert!(render(&mut app, 110, 30).contains("press a key"));
    app.key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::ALT));
    assert_eq!(
        app.settings
            .as_ref()
            .unwrap()
            .config
            .keys
            .keys(Shortcut::Quit),
        vec![Key::try_from("Alt-q".to_owned()).unwrap()]
    );

    // Add a second key `Q` with `a`.
    app.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::SHIFT));
    assert_eq!(
        app.settings
            .as_ref()
            .unwrap()
            .config
            .keys
            .keys(Shortcut::Quit),
        vec![
            Key::try_from("Alt-q".to_owned()).unwrap(),
            Key::try_from("Q".to_owned()).unwrap(),
        ]
    );

    // Reserved keys are rejected.
    app.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    app.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
    assert!(app.settings.as_ref().unwrap().message.contains("reserved"));

    // Settings cannot lose its last key.
    app.settings.as_mut().unwrap().shortcut = Shortcut::Settings as usize;
    app.key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
    assert!(!app
        .settings
        .as_ref()
        .unwrap()
        .config
        .keys
        .keys(Shortcut::Settings)
        .is_empty());

    // Resetting all restores defaults.
    app.key(KeyEvent::new(KeyCode::Char('R'), KeyModifiers::SHIFT));
    assert!(app.settings.as_ref().unwrap().config.keys.is_default());
}
