use anyhow::{bail, Context, Result};
use clap::Parser;
use ma_tui::{
    cli::Args,
    ui::{self, App, PlayerView, TrackView},
};
use std::io::IsTerminal;

fn dispatch(
    app: &mut App,
    action: ui::Action,
    requests: &tokio::sync::mpsc::Sender<ma_tui::controller::Request>,
    selection: &tokio::sync::watch::Sender<Option<String>>,
) {
    if let ui::Action::Select(id) = action {
        if selection.send(Some(id)).is_err() {
            app.status = "API worker stopped".into();
        }
    } else {
        let request = action.clone();
        if let Err(error) = requests.try_send(ma_tui::controller::Request::new(
            app.selected_id.clone(),
            action,
        )) {
            ma_tui::presentation::not_sent(app, &error.into_inner().action);
        } else {
            ma_tui::presentation::sent(app, &request, std::time::Instant::now());
        }
    }
}

/// How often a copy that is not the speaker looks whether it can be.
const TAKEOVER: std::time::Duration = std::time::Duration::from_secs(2);

/// Make this computer a speaker. Must run inside the async runtime.
fn start_speaker(
    config: &ma_tui::config::Config,
    token: &str,
    schema: std::sync::Arc<std::sync::atomic::AtomicU32>,
) -> anyhow::Result<(ma_tui::audio::AudioHandle, ma_tui::visualizer::Analyzer)> {
    // The visualizer analyzes only what this endpoint plays.
    let spectrum = ma_tui::visualizer::Analyzer::new();
    let audio = ma_tui::audio::start(
        ma_tui::audio::AudioConfig {
            server: config.server.clone(),
            token: token.to_owned(),
            player_id: config.player_id.clone(),
            player_name: config.player_name.clone(),
            device_id: config.device_id.clone(),
            output_buffer_frames: config.output_buffer_frames,
            stream_format: config.stream_format,
            volume: config
                .remember_volume
                .then(|| ma_tui::volume::load(&config.player_id))
                .flatten()
                .unwrap_or(config.volume),
            muted: false,
            schema: Some(schema),
        },
        Some(std::sync::Arc::new(spectrum.clone())),
    )?;
    Ok((audio, spectrum))
}

/// Fictional chapters at fixed starts, for the offline demo.
fn demo_chapters(names: &[&str]) -> Vec<ma_tui::chapters::Chapter> {
    names
        .iter()
        .zip([0.0, 45.0, 120.0, 200.0])
        .enumerate()
        .map(|(index, (name, start))| ma_tui::chapters::Chapter {
            position: Some(index as u64 + 1),
            name: (*name).into(),
            start,
            end: None,
        })
        .collect()
}

fn demo() -> App {
    App {
        demo: true,
        connected: true,
        title: "Sample track — offline preview".into(),
        artist: "Fictional artist · no audio or network".into(),
        status: "Offline demo: controls do not affect any server".into(),
        selected_id: Some("demo".into()),
        // A sleep timer waiting for paused playback, which has no time to show.
        players: vec![PlayerView {
            details: serde_json::json!({
                "sleep_timer_mode": "end_of_chapter",
                "sleep_timer_expires_at": null,
            }),
            id: "demo".into(),
            name: "This computer (demo)".into(),
            available: true,
            state: "paused".into(),
            volume: Some(30),
        }],
        queue: vec![TrackView {
            title: "Sample track — offline preview".into(),
            artist: "Fictional artist".into(),
            duration: 240.0,
            ..Default::default()
        }],
        // Fictional chapters, so chapter display and navigation can be seen
        // without a server.
        queue_details: serde_json::json!({"current_item":{"media_item":{
            "uri":"demo://track/sample","media_type":"track","name":"Sample track"
        },"streamdetails":{
            // Tracks have no bookmarks; this one shows them for the demo.
            "media_type":"audiobook","provider":"demo","item_id":"sample"
        }}}),
        schema: Some(ma_tui::bookmarks::SCHEMA),
        chapters: ma_tui::chapters::Chapters {
            uri: "demo://track/sample".into(),
            list: demo_chapters(&["Opening", "Theme", "Bridge", "Coda"]),
        },
        elapsed: 72.0,
        duration: 240.0,
        ..App::default()
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<()> {
    let args = Args::parse();
    if args.init {
        let path = ma_tui::cli::config_path(args.config)?;
        ma_tui::cli::initialize(&path)?;
        println!(
            "Created {}. Run ma-tui --setup to configure the server, login and local speaker.",
            path.display()
        );
        return Ok(());
    }
    if args.demo && args.snapshot {
        let mut app = demo();
        ma_tui::theme::reload(&mut app.palette, &ma_tui::theme::paths());
        app.count_down(0.0);
        let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 30))?;
        terminal.draw(|f| ui::draw(f, &mut app))?;
        for row in terminal.backend().buffer().content.chunks(110) {
            println!("{}", row.iter().map(|c| c.symbol()).collect::<String>());
        }
        return Ok(());
    }
    if args.demo {
        return ma_tui::terminal_ui::run(
            demo(),
            |_| false,
            |app, action| {
                if let ui::Action::Search(query) = action {
                    app.results = app
                        .queue
                        .iter()
                        .filter(|t| t.title.to_lowercase().contains(&query.to_lowercase()))
                        .cloned()
                        .collect();
                    app.search = if app.results.is_empty() {
                        ui::Search::Nothing(query)
                    } else {
                        ui::Search::Idle
                    };
                    app.status = "Demo search complete (fictional offline data)".into();
                } else if let ui::Action::LoadDetails { uri, title } = action {
                    // A fictional item, so the pane can be seen offline.
                    let item = serde_json::json!({
                        "name": title,
                        "duration": 2712,
                        "season": uri.contains("podcast_episode").then_some(2),
                        "episode_number": uri.contains("podcast_episode").then_some(14),
                        "podcast": if uri.contains("podcast_episode") { Some("Fictional show") } else { None }.map(|name| serde_json::json!({ "name": name })),
                        "authors": if uri.contains("audiobook") { vec!["Fictional author"] } else { vec![] },
                        "metadata": {
                            "release_date": "2026-11-01T06:00:00+00:00",
                            "performers": ["Fictional host", "Fictional guest"],
                            "links": [{"type": "website", "url": "https://example.com/episode"}],
                            "chapters": [{"position": 1, "name": "Opening", "start": 0}],
                            "description": "<p>A <b>fictional</b> item for the offline demo.</p>\
                                <ul><li>No server was asked</li><li>No audio plays</li></ul>\
                                <p>Show notes arrive as HTML &amp; are shown as plain text.</p>"
                        }
                    });
                    ma_tui::presentation::apply(
                        app,
                        ma_tui::controller::Update::Details {
                            uri,
                            result: Ok(item),
                        },
                    );
                } else if let ui::Action::LoadLyrics { uri, .. } = action {
                    // Written for the demo; the sample track is at 1:12.
                    let lrc = "[00:40.00]This line was written for a demo\n\
                        [00:55.00]No server sent it, and no one sang it\n\
                        [01:10.00]The marker shows the line being played\n\
                        [01:25.00]Then moves on when the next one starts\n\
                        [01:40.00]\n[02:10.00]A gap like that one marks no line";
                    ma_tui::presentation::apply(
                        app,
                        ma_tui::controller::Update::Transcript {
                            uri,
                            result: Ok(ma_tui::lyrics::as_transcript(&serde_json::json!([
                                null, lrc
                            ]))),
                        },
                    );
                } else if let ui::Action::LoadBookmarks { uri, copy } = action {
                    let bookmark = |start, name: &str| ma_tui::bookmarks::Bookmark {
                        start,
                        name: name.into(),
                    };
                    ma_tui::presentation::apply(
                        app,
                        ma_tui::controller::Update::Bookmarks {
                            uri,
                            copy,
                            result: Ok(vec![
                                bookmark(31.0, "A fictional place"),
                                bookmark(150.0, "Another one"),
                            ]),
                        },
                    );
                } else if let ui::Action::EditPlaylist {
                    position, change, ..
                } = action
                {
                    ma_tui::playlists::demo_edit(app, position, change);
                } else if let ui::Action::LoadChapters { uri } = action {
                    // Fictional chapters, so the picker can be seen offline.
                    let chapters = demo_chapters(&["Opening", "Theme", "Bridge", "Coda"]);
                    ma_tui::presentation::apply(
                        app,
                        ma_tui::controller::Update::ChapterList {
                            uri,
                            result: Ok(chapters),
                        },
                    );
                } else if let ui::Action::Browse { generation, target } = action {
                    app.music
                        .apply(generation, Ok((ma_tui::music::demo_listing(&target), None)));
                } else {
                    app.status = "Offline demo: no command was sent".into();
                }
            },
        )
        .map(|_| ());
    }
    if args.check_art {
        use ma_tui::artwork;
        let cells = artwork::cell_pixels();
        println!(
            "TERM          {}",
            std::env::var("TERM").unwrap_or_default()
        );
        println!(
            "TERM_PROGRAM  {}",
            std::env::var("TERM_PROGRAM").unwrap_or_default()
        );
        println!(
            "cell size     {}",
            match cells {
                Some((w, h)) => format!("{w}x{h} pixels"),
                None => "not reported — only half blocks are possible".into(),
            }
        );
        println!(
            "TMUX          {}",
            if std::env::var_os("TMUX").is_some() {
                "yes — a multiplexer mostly will not forward pixels"
            } else {
                "no"
            }
        );
        println!(
            "ZELLIJ        {}",
            if std::env::var_os("ZELLIJ").is_some() {
                "yes — a multiplexer mostly will not forward pixels"
            } else {
                "no"
            }
        );
        for setting in [
            ma_tui::config::AlbumArt::Auto,
            ma_tui::config::AlbumArt::Kitty,
            ma_tui::config::AlbumArt::Sixel,
            ma_tui::config::AlbumArt::Blocks,
        ] {
            println!(
                "album_art = {:<8} draws {}",
                format!("{setting:?}").to_lowercase(),
                artwork::renderer(setting).1
            );
        }
        let art = artwork::test_pattern(96);
        println!("\nHalf blocks (should work in any terminal):");
        for line in art.half_blocks(24, 12) {
            // Re-emit the styled cells as plain ANSI: no interface is running.
            let mut out = String::new();
            for span in line.spans {
                if let (
                    Some(ratatui::style::Color::Rgb(r, g, b)),
                    Some(ratatui::style::Color::Rgb(br, bg, bb)),
                ) = (span.style.fg, span.style.bg)
                {
                    out.push_str(&format!("\x1b[38;2;{r};{g};{b}m\x1b[48;2;{br};{bg};{bb}m▀"));
                }
            }
            println!("{out}\x1b[0m");
        }
        if let Some((w, h)) = cells {
            let (columns, rows) = artwork::square(24, 12, cells);
            println!("\nKitty graphics (the same square, only in a terminal that draws them):");
            // The image leaves the cursor alone, so step past it.
            print!("{}", art.kitty((columns * w, rows * h), columns, rows));
            println!("{}", "\n".repeat(rows as usize));
            println!("\nSixel (a square with four quadrants and a white diagonal):");
            println!("{}", art.sixel(columns * w, rows * h));
        }
        println!("\nIf the square auto picks is missing, stretched or striped, set");
        println!("album_art = \"blocks\" and tell me which of those it was.");
        return Ok(());
    }
    if args.list_devices {
        let devices = ma_tui::audio::devices()?;
        if devices.is_empty() {
            println!("No usable audio output devices found");
        }
        for device in devices {
            println!("{}\n  {}", device.id, device.name);
        }
        return Ok(());
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        bail!("An interactive terminal is required; use --demo --snapshot for plain output");
    }
    let path = ma_tui::cli::config_path(args.config)?;
    let mut config = if path.exists() {
        ma_tui::config::Config::parse(
            &std::fs::read_to_string(&path).context("Cannot read configuration")?,
        )?
    } else {
        ma_tui::config::Config {
            local_playback: true,
            ..Default::default()
        }
    };
    // Overrides used before each rename stay readable, newest first, so an
    // existing setup keeps working without being reconfigured.
    let mut token = std::env::var("MA_TUI_TOKEN")
        .or_else(|_| std::env::var("LOCAL_MATUI_TOKEN"))
        .or_else(|_| std::env::var("MATUI_TOKEN"))
        .ok();
    if token.is_none() && path.exists() {
        token = ma_tui::credentials::load(&config.server, &config.player_id)
            .await
            .ok();
    }
    if args.setup || token.is_none() || !path.exists() {
        if let Some((next_config, next_token)) =
            ma_tui::settings::run(config.clone(), token.clone(), &path)?
        {
            config = next_config;
            token = Some(next_token);
        }
    }
    let Some(mut token) = token else {
        return Ok(());
    };
    // Kept from one round to the next while its settings stay the same, so that
    // changing others does not interrupt the music.
    let mut speaker: Option<(
        ma_tui::audio::AudioHandle,
        ma_tui::visualizer::Analyzer,
        ma_tui::single::Claim,
    )> = None;
    let mut selected: Option<String> = None;
    let (update_tx, update_rx) = tokio::sync::watch::channel(None);
    if !args.demo && config.check_updates {
        tokio::spawn(async move {
            if let Some(latest) = ma_tui::update::check_in_background().await {
                let _ = update_tx.send(Some(latest));
            }
        });
    }
    loop {
        let token_value = &token;
        let api = ma_tui::api::ApiClient::new(&config.server, token_value)?;
        // The schema decides a few request shapes. Until it is known the 2.10.x
        // shapes are used, which newer servers also accept, so startup does not
        // wait for it.
        tokio::spawn({
            let api = api.clone();
            async move {
                let _ = api.refresh_schema().await;
            }
        });
        let schema = api.schema_handle();
        let local = (args.local || config.local_playback) && !args.remote_only;
        let claim = match speaker.is_none() && local {
            true => ma_tui::single::claim(&config.player_id).await,
            false => None,
        };
        if let Some(claim) = claim {
            let (audio, spectrum) = start_speaker(&config, token_value, schema.clone())?;
            speaker = Some((audio, spectrum, claim));
        }
        // Another copy already is this speaker, which this one still controls.
        let elsewhere = local && speaker.is_none();
        let mut tell = elsewhere;
        let mut waiting = elsewhere.then(std::time::Instant::now);
        // The server says when something changed; polling is the safety net.
        let (events, stream) = match ma_tui::events::Events::start(&config.server, token_value) {
            Ok((events, stream)) => (Some(events), Some(stream)),
            Err(_) => (None, None),
        };
        let renderer = ma_tui::artwork::renderer(config.album_art).0;
        let covers = config.album_art.enabled().then(|| renderer.source_size());
        let mut controller = ma_tui::controller::Controller::start(api, stream, covers);
        let requests = controller.requests.clone();
        let refresh = controller.requests.clone();
        let selection = controller.selection.clone();
        let audio_status =
            std::cell::RefCell::new(speaker.as_ref().map(|(audio, ..)| audio.status.clone()));
        let local_id = if local {
            Some(config.player_id.as_str())
        } else {
            None
        };
        let mut app = App {
            // Only real device output produces samples; a remote speaker
            // never routes audio through this machine.
            spectrum: speaker.as_ref().map(|(_, spectrum, _)| spectrum.clone()),
            // The library is where browsing starts when it has a pane.
            focus: match config.layout {
                ma_tui::config::Layout::Classic | ma_tui::config::Layout::Custom => {
                    ui::Focus::Players
                }
                ma_tui::config::Layout::Panes => ui::Focus::Music,
            },
            renderer,
            local_endpoint: local_id.map(str::to_owned),
            speaker_elsewhere: elsewhere,
            ..App::default()
        };
        ma_tui::settings::show(&mut app, &config);
        if selected.is_some() {
            app.selected_id = selected.take();
            let _ = selection.send(app.selected_id.clone());
        }
        let editor = std::cell::RefCell::new(ma_tui::settings::Editor::new(
            config.clone(),
            Some(token.clone()),
            &path,
        ));
        // The speaker gives up after repeated failures; leaving the settings
        // is how to have it try again.
        let gave_up = || {
            audio_status
                .borrow()
                .as_ref()
                .is_some_and(|status| status.borrow().state == "failed")
        };
        // What to go round again with, once the interface has ended.
        let next = std::cell::RefCell::new(None);
        let restart = |app: &mut App, config, token| {
            *next.borrow_mut() = Some((config, token, app.selected_id.clone()));
            app.exit = true;
        };
        let mut shown = config.clone();
        let mut remembered = None;
        if elsewhere {
            app.audio_status = "Local audio · in another MA-TUI".into();
        }
        let server_base = config.server.trim_end_matches('/').to_owned();
        // The media controls belong to the copy that is the speaker.
        let (media_wanted, wanted) = tokio::sync::watch::channel(!elsewhere);
        let (mut mpris_state, mut mpris_commands, mpris) = if config.mpris {
            let (state, receiver) =
                tokio::sync::watch::channel(ma_tui::mpris::NowPlaying::default());
            let (commands, actions) = tokio::sync::mpsc::unbounded_channel();
            match ma_tui::mpris::Mpris::start(commands, receiver, config.notifications, wanted)
                .await
            {
                Ok(mpris) => (Some(state), Some(actions), Some(mpris)),
                Err(error) => {
                    app.status = format!("Media keys unavailable: {error}");
                    (None, None, None)
                }
            }
        } else {
            (None, None, None)
        };
        let result = ma_tui::terminal_ui::run(
            app,
            |app| {
                let (mut changed, saved) = editor.borrow_mut().poll(app);
                if let Some((new, new_token)) = saved {
                    if new_token == token
                        && ma_tui::settings::only_display(&shown, &new)
                        && !gave_up()
                    {
                        ma_tui::settings::show(app, &new);
                        app.status = "Settings saved".into();
                        shown = new;
                    } else {
                        restart(app, new, new_token);
                    }
                }
                if shown.check_updates && app.update_available.is_none() {
                    if let Some(latest) = *update_rx.borrow() {
                        app.update_available = Some(latest.to_string());
                        changed = true;
                    }
                }
                while let Ok(update) = controller.updates.try_recv() {
                    if let Some(action) = ma_tui::presentation::apply(app, update) {
                        let _ = refresh.try_send(ma_tui::controller::Request::new(
                            app.selected_id.clone(),
                            action,
                        ));
                    }
                    changed = true;
                }
                if let Some(endpoint) = local_id {
                    if let Some(id) = ma_tui::presentation::select_local(app, endpoint) {
                        let _ = selection.send(Some(id));
                        changed = true;
                    }
                }
                // Connecting says something of its own, so this comes after it.
                if tell && app.connected {
                    app.status = ui::ELSEWHERE.into();
                    tell = false;
                    changed = true;
                }
                // That copy may have quit, or worse, since the last look.
                if waiting.is_some_and(|last| last.elapsed() >= TAKEOVER) {
                    waiting = Some(std::time::Instant::now());
                    if let Some(claim) = ma_tui::single::try_claim(&config.player_id) {
                        waiting = None;
                        tell = false;
                        app.speaker_elsewhere = false;
                        let _ = media_wanted.send(true);
                        app.status = match start_speaker(&shown, &token, schema.clone()) {
                            Ok((audio, spectrum)) => {
                                app.spectrum = Some(spectrum.clone());
                                *audio_status.borrow_mut() = Some(audio.status.clone());
                                speaker = Some((audio, spectrum, claim));
                                ui::TAKEN_OVER.into()
                            }
                            Err(error) => format!("Local audio could not start: {error}"),
                        };
                        changed = true;
                    }
                }
                if let Some((audio, ..)) = speaker.as_ref().filter(|_| shown.remember_volume) {
                    let volume = Some(audio.volume());
                    if remembered != volume {
                        remembered = volume;
                        ma_tui::volume::save(&config.player_id, audio.volume());
                    }
                }
                if let Some(status) = audio_status.borrow().as_ref() {
                    let status = status.borrow();
                    let line = ma_tui::presentation::local_audio_status_line(
                        &status.state,
                        &status.detail,
                        &app.queue_details,
                    );
                    changed |= app.local_audio(line, std::time::Instant::now());
                }
                if let (Some(state), Some(commands)) =
                    (mpris_state.as_mut(), mpris_commands.as_mut())
                {
                    let snapshot = ma_tui::mpris::snapshot(app, &server_base);
                    let _ = state.send_if_modified(|current| {
                        if current == &snapshot {
                            false
                        } else {
                            *current = snapshot;
                            true
                        }
                    });
                    let now = state.borrow();
                    while let Ok(command) = commands.try_recv() {
                        if let Some(action) = ma_tui::mpris::action(command, &now, &app.queue_id) {
                            dispatch(app, action, &requests, &selection);
                            changed = true;
                        }
                    }
                }
                changed
            },
            |app, action| match action {
                ui::Action::OpenSettings => editor.borrow_mut().open(app),
                ui::Action::SaveSettings => editor.borrow_mut().save(app),
                ui::Action::CloseSettings => {
                    let mut editor = editor.borrow_mut();
                    editor.close(app);
                    if gave_up() {
                        restart(app, editor.config().clone(), token.clone());
                    }
                }
                ui::Action::OpenLayoutEditor => {
                    let layout_ed = ma_tui::layout_editor::LayoutEditor::open(
                        app.layout,
                        app.custom_layout.clone(),
                    );
                    app.layout = ma_tui::config::Layout::Custom;
                    app.custom_layout = Some(layout_ed.tree.clone());
                    app.layout_editor = Some(layout_ed);
                }
                ui::Action::SaveLayout(tree) => {
                    let mut editor = editor.borrow_mut();
                    editor.set_layout(ma_tui::config::Layout::Custom, Some(tree));
                    match editor.config().save(&path) {
                        Ok(()) => app.status = "Custom layout saved".into(),
                        Err(error) => app.status = format!("Could not save layout: {error}"),
                    }
                }
                action => dispatch(app, action, &requests, &selection),
            },
        );
        if let Some(mpris) = mpris {
            mpris.shutdown().await;
        }
        controller.shutdown().await;
        if let Some(events) = events {
            events.shutdown().await;
        }
        let failed = gave_up();
        let next = next.into_inner().filter(|_| result.is_ok());
        let keep = !failed
            && next.as_ref().is_some_and(|(new, new_token, _)| {
                *new_token == token && ma_tui::settings::same_speaker(&config, new)
            });
        if !keep {
            if let Some((audio, _, _claim)) = speaker.take() {
                // One that only changes its settings is back in a moment, and
                // what it was playing goes on.
                if next.as_ref().is_some_and(|(new, ..)| {
                    (args.local || new.local_playback) && !args.remote_only
                }) {
                    audio.shutdown().await;
                } else {
                    audio.leave().await;
                }
            }
        }
        result?;
        let Some((new, new_token, player)) = next else {
            if shown.check_updates {
                if let Some(latest) = *update_rx.borrow() {
                    eprintln!(
                        "\n{}",
                        ma_tui::update::exit_notice(latest, ma_tui::update::Origin::detect())
                    );
                }
            }
            return Ok(());
        };
        // Another server has other players.
        selected = player.filter(|_| new.server == config.server);
        (config, token) = (new, new_token);
    }
}
