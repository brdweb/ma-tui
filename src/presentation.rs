use crate::{
    controller::Update,
    controls::{Entry, InputKind, Menu, Prompt, PromptTarget},
    music::{Media, Target},
    ui::{Action, App, PlayerView, Search, TrackView},
};
use std::fmt::Write as _;

fn display(text: String) -> String {
    text.chars().filter(|c| !c.is_control()).take(512).collect()
}

/// Lower case and without the accents of the Latin alphabets, so that names
/// sort consistently.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à'..='å' => 'a',
            'ç' => 'c',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ñ' => 'n',
            'ò'..='ö' | 'ø' => 'o',
            'ù'..='ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c => c,
        })
        .collect()
}

fn codec_label(raw: &str) -> Option<&str> {
    if raw.len() > 32 {
        return None;
    }
    let raw = raw.trim();
    let codec = if raw
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("audio/"))
    {
        &raw[6..]
    } else {
        raw
    };
    let codec = if codec
        .get(..2)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("x-"))
    {
        &codec[2..]
    } else {
        codec
    };
    let codec = if codec.eq_ignore_ascii_case("mpeg") {
        "mp3"
    } else {
        codec
    };
    (!codec.is_empty()
        && codec.len() <= 12
        && !codec.eq_ignore_ascii_case("unknown")
        && codec
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(codec)
}

fn audio_codec(format: &serde_json::Value) -> Option<&str> {
    format["codec_type"]
        .as_str()
        .and_then(codec_label)
        .or_else(|| format["content_type"].as_str().and_then(codec_label))
}

fn mapped_audio_format(mapping: &serde_json::Value) -> Option<&serde_json::Value> {
    mapping
        .get("audio_format")
        .filter(|format| audio_codec(format).is_some())
}

/// What the current queue item says about its file.
fn playing_format(queue_details: &serde_json::Value) -> Option<&serde_json::Value> {
    let current = &queue_details["current_item"];
    let media = &current["media_item"];
    // Streamdetails describes the queued file. A library mapping may describe
    // another version, so never use its quality while streamdetails is present.
    if let Some(stream) = current.get("streamdetails").filter(|v| v.is_object()) {
        stream
            .get("audio_format")
            .filter(|v| audio_codec(v).is_some())
    } else {
        let mappings = media["provider_mappings"].as_array();
        // Prefer the current provider when identifiable; otherwise take the
        // first mapping with usable audio format information.
        mappings
            .and_then(|mappings| {
                let provider = media["provider"].as_str();
                let item_id = media["item_id"].as_str();
                mappings
                    .iter()
                    .filter(|mapping| {
                        provider.is_some_and(|provider| {
                            mapping["provider_instance"].as_str() == Some(provider)
                                || mapping["provider_domain"].as_str() == Some(provider)
                        }) && item_id.is_some_and(|id| mapping["item_id"].as_str() == Some(id))
                    })
                    .find_map(mapped_audio_format)
                    .or_else(|| mappings.iter().find_map(mapped_audio_format))
            })
            .or_else(|| {
                media
                    .pointer("/metadata/audio_format")
                    .filter(|v| audio_codec(v).is_some())
            })
    }
}

/// In kbps, which is what Music Assistant sends. Anything too high for that is
/// in bits per second, as Music Assistant itself takes it.
fn bit_rate(format: &serde_json::Value) -> Option<u64> {
    match format["bit_rate"].as_u64()? {
        kbps @ 1..=10_000 => Some(kbps),
        bps @ 10_001..=10_000_000 => Some((bps + 500) / 1_000),
        _ => None,
    }
}

/// The quality of the file being played, and what becomes of it on the way to
/// `player`: the format sent there if that is another one, then what was done
/// to the sound. Each part can be shown without those after it.
pub fn quality(queue_details: &serde_json::Value, player: Option<&str>) -> Vec<String> {
    let Some(source) = playing_format(queue_details).and_then(format_label) else {
        return Vec::new();
    };
    let mut parts = vec![source];
    let chain = &queue_details["current_item"]["streamdetails"]["audio_processing"];
    let outputs = chain["outputs"].as_array().map_or(&[][..], Vec::as_slice);
    // The members of a group can get different things. One output is for all.
    let output = match outputs {
        [output] => Some(output),
        _ => outputs.iter().find(|output| {
            output["player_ids"]
                .as_array()
                .is_some_and(|ids| ids.iter().any(|id| id.as_str() == player && id.is_string()))
        }),
    };
    let Some(output) = output else {
        return parts;
    };
    if let Some(sent) = format_label(&output["output_format"]).filter(|sent| *sent != parts[0]) {
        parts.push(format!(" → {sent}"));
    }
    if output["fidelity"]["bit_perfect"] == true {
        parts.push(" · bit-perfect".into());
        return parts;
    }
    let done = changes(&chain["queue_processing"], &output["dsp"]);
    if !done.is_empty() {
        parts.push(format!(" · {}", done.join(", ")));
    }
    parts
}

/// What Music Assistant did to the sound itself. What the source did is not
/// its doing.
fn changes(queue: &serde_json::Value, dsp: &serde_json::Value) -> Vec<String> {
    let mut done = Vec::new();
    let mode = |value: &serde_json::Value| {
        value
            .as_str()
            .is_some_and(|mode| !matches!(mode, "disabled" | "source" | "unknown"))
    };
    let normalization = &queue["normalization"];
    if mode(&normalization["mode"]) && normalization["applied_gain_db"].as_f64() != Some(0.0) {
        done.push("levelled".into());
    }
    if dsp["filters"].as_array().is_some_and(|f| !f.is_empty())
        || dsp["room_correction_name"].is_string()
        || dsp["loudness_bass_db"].as_f64().is_some_and(|db| db != 0.0)
    {
        done.push("DSP".into());
    }
    if mode(&queue["crossfade_mode"]) {
        done.push("crossfade".into());
    }
    if let Some(speed) = queue["playback_speed"]
        .as_f64()
        .filter(|speed| *speed != 1.0 && (0.1..=10.0).contains(speed))
    {
        done.push(format!("{speed:.2}").trim_end_matches('0').to_owned() + "×");
    }
    done
}

/// A format such as `FLAC 96 kHz 24-bit` or `MP3 320 kbps 44.1 kHz`.
fn format_label(format: &serde_json::Value) -> Option<String> {
    const LOSSLESS: [&str; 9] = [
        "FLAC", "ALAC", "WAV", "AIFF", "AIF", "APE", "WAVPACK", "TAK", "PCM",
    ];
    let mut codec = audio_codec(format)?.to_ascii_uppercase();
    // Such as s16le: the bit depth follows anyway.
    if codec.starts_with("PCM_")
        || (codec.len() == 5 && codec.ends_with(['E']) && codec.starts_with(['S', 'F']))
    {
        codec = "PCM".into();
    }
    let lossless =
        LOSSLESS.contains(&codec.as_str()) || ["DSD", "DSF"].iter().any(|p| codec.starts_with(p));
    let mut line = codec;
    // A bit rate says little about a lossless file, and lossy ones have no bit
    // depth, though the server gives them one.
    if let Some(kbps) = bit_rate(format).filter(|_| !lossless) {
        let _ = write!(line, " {kbps} kbps");
    }
    write_sample_rate(&mut line, format);
    if lossless {
        write_bit_depth(&mut line, format);
    }
    match format["channels"].as_u64() {
        Some(1) => line.push_str(" mono"),
        Some(channels @ 3..=8) => {
            let _ = write!(line, " {channels}ch");
        }
        _ => {}
    }
    Some(line)
}

fn write_sample_rate(line: &mut String, format: &serde_json::Value) {
    if let Some(rate) = format["sample_rate"]
        .as_u64()
        .filter(|rate| (8_000..=384_000).contains(rate))
    {
        if rate % 1_000 == 0 {
            let _ = write!(line, " {} kHz", rate / 1_000);
        } else if rate % 100 == 0 {
            let _ = write!(line, " {}.{} kHz", rate / 1_000, (rate % 1_000) / 100);
        }
    }
}

fn write_bit_depth(line: &mut String, format: &serde_json::Value) {
    if let Some(depth) = format["bit_depth"]
        .as_u64()
        .filter(|depth| (8..=64).contains(depth))
    {
        let _ = write!(line, " {depth}-bit");
    }
}

/// A short status for the local speaker, followed only by file information
/// supplied by the current MA queue item (never by the output stream).
pub fn local_audio_line(state: &str, queue_details: &serde_json::Value) -> String {
    let state = state.trim();
    let state = if !state.is_empty()
        && state.len() <= 16
        && state.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
    {
        state
    } else {
        "unknown"
    };
    let mut line = format!("Local audio · {state}");
    let Some(format) = playing_format(queue_details) else {
        return line;
    };
    let Some(codec) = audio_codec(format) else {
        return line;
    };

    line.push_str(" · ");
    line.extend(codec.bytes().map(|b| b.to_ascii_uppercase() as char));
    // Numeric limits keep server-supplied metadata sensible and the full line
    // under 80 visible characters, even when every optional field is present.
    if let Some(kbps) = bit_rate(format) {
        let _ = write!(line, " {kbps} kbps");
    }
    write_sample_rate(&mut line, format);
    write_bit_depth(&mut line, format);
    match format["channels"].as_u64() {
        Some(1) => line.push_str(" mono"),
        Some(2) => line.push_str(" stereo"),
        Some(channels @ 3..=8) => {
            let _ = write!(line, " {channels}ch");
        }
        _ => {}
    }
    line
}

/// Return a fixed, safe reconnect reason. Runtime error text may include peer
/// input, so it is never rendered directly.
fn audio_status_hint(state: &str, detail: &str) -> Option<&'static str> {
    match (state, detail) {
        (
            "reconnecting",
            "Audio proxy connection failed"
            | "Audio proxy authentication send failed"
            | "Audio proxy authentication failed"
            | "Audio proxy authentication timed out"
            | "Sendspin handshake timed out"
            | "Sendspin handshake failed",
        ) => Some("connection failed"),
        ("reconnecting", "Audio proxy disconnected" | "Audio connection closed") => {
            Some("connection lost")
        }
        (
            "reconnecting",
            "Audio receive queue overflow" | "Audio worker queue full or unavailable",
        ) => Some("receiver overloaded"),
        ("failed", "Audio worker queue overflow") => Some("worker queue overflow"),
        ("failed", "Audio output failed" | "Audio worker stopped") => Some("output stopped"),
        _ => None,
    }
}

/// A local-audio status with an optional fixed reconnect reason. The reason is
/// deliberately a small allowlist rather than the raw runtime detail.
pub fn local_audio_status_line(
    state: &str,
    detail: &str,
    queue_details: &serde_json::Value,
) -> String {
    let mut line = local_audio_line(state, queue_details);
    let Some(hint) = audio_status_hint(state.trim(), detail) else {
        return line;
    };
    let state_end = line["Local audio · ".len()..]
        .find(" · ")
        .map_or(line.len(), |offset| "Local audio · ".len() + offset);
    line.insert_str(state_end, &format!(" · {hint}"));
    line
}

/// A library event names its library URI, while rows may be provider mappings.
fn matches_media(media: &Media, uri: &str, item: Option<&serde_json::Value>) -> bool {
    (!uri.is_empty() && media.uri == uri)
        || item
            .and_then(|item| item["provider_mappings"].as_array())
            .is_some_and(|mappings| {
                !media.id.is_empty()
                    && !media.provider.is_empty()
                    && mappings.iter().any(|mapping| {
                        mapping["item_id"].as_str() == Some(media.id.as_str())
                            && (mapping["provider_instance"].as_str()
                                == Some(media.provider.as_str())
                                || mapping["provider_domain"].as_str()
                                    == Some(media.provider.as_str()))
                    })
            })
}

/// MA can expose the embedded Sendspin endpoint behind a universal player.
/// Select its public player ID, keeping control/queue routing on that wrapper.
pub fn select_local(app: &mut App, endpoint: &str) -> Option<String> {
    if app.selected_id.is_some() || !app.connected || endpoint.is_empty() {
        return None;
    }
    let index = app
        .players
        .iter()
        .position(|p| p.available && matches_endpoint(p, endpoint))?;
    let id = app.players[index].id.clone();
    app.selected_id = Some(id.clone());
    app.player_cursor = index;
    Some(id)
}

/// Whether a player is MA-TUI's own endpoint, directly or as the player MA puts
/// in front of it. A universal wrapper lists the endpoint in `output_protocols`;
/// later servers give every player an id of their own, call its own output
/// `native`, and name the endpoint in `protocols` instead. Display names are
/// never identity matches.
pub fn matches_endpoint(player: &PlayerView, endpoint: &str) -> bool {
    let lists = |list: &str, id: &str| {
        player.details[list]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v[id].as_str() == Some(endpoint))
    };
    !endpoint.is_empty()
        && (player.id == endpoint
            || lists("output_protocols", "output_protocol_id")
            || lists("protocols", "protocol_id"))
}

/// Apply network snapshots only to the player/query they were requested for.
/// Returns work the update implies, for the caller to submit.
pub fn apply(app: &mut App, event: Update) -> Option<crate::ui::Action> {
    if matches!(
        event,
        Update::Notice(_)
            | Update::PlaylistEdited { .. }
            | Update::Playlists { .. }
            | Update::ChapterList { .. }
            | Update::Bookmarks { .. }
            | Update::Details { .. }
            | Update::Transcript { .. }
            | Update::Offline(_)
    ) {
        app.pending = None;
        if app.status == crate::ui::PENDING {
            app.status.clear();
        }
    }
    match event {
        Update::Browse(generation, result) => app.music.apply(generation, result),
        Update::Players(players) => {
            let cursor_id = app.players.get(app.player_cursor).map(|p| p.id.clone());
            app.players = players
                .into_iter()
                .map(|p| PlayerView {
                    details: p.details,
                    id: p.id,
                    name: display(p.name),
                    state: display(p.state),
                    volume: p.volume,
                    available: p.available,
                })
                .collect();
            // The server lists them as they happened to register. What plays is
            // not part of the order, or rows would move under the pointer.
            let own = app.local_endpoint.as_deref().unwrap_or_default();
            app.players.sort_by_cached_key(|p| {
                let name = fold(&p.name);
                (!matches_endpoint(p, own), !p.available, name, p.id.clone())
            });
            app.player_cursor = cursor_id
                .and_then(|id| app.players.iter().position(|p| p.id == id))
                .unwrap_or(0);
            if !app.connected {
                app.status = "Connected · select a player; controls act on that player".into();
            }
            app.connected = true;
            app.unreachable = false;
        }
        Update::Queue(id, result) if app.selected_id.as_deref() == Some(id.as_str()) => {
            app.leaving = None;
            match result {
                Ok(queue) => {
                    app.forget_queue_error();
                    let highlighted = app.queue.get(app.queue_cursor).map(|t| t.id.clone());
                    let item = |details: &serde_json::Value| {
                        details["current_item"]["queue_item_id"].clone()
                    };
                    // A seek or held position concerns only what played then.
                    if app.queue_id != queue.id || item(&app.queue_details) != item(&queue.details)
                    {
                        app.forget_position();
                    }
                    app.queue_id = queue.id;
                    app.queue_details = queue.details;
                    app.title = if queue.current_title.is_empty() {
                        "Nothing playing".into()
                    } else {
                        display(queue.current_title)
                    };
                    app.artist = display(queue.current_artist);
                    let measured = queue.measured.unwrap_or_else(std::time::Instant::now);
                    app.take_position(queue.elapsed, measured);
                    app.duration = queue.duration;
                    app.queue = queue
                        .items
                        .into_iter()
                        .map(|t| TrackView {
                            id: t.id,
                            media: t.media,
                            title: display(t.title),
                            artist: display(t.artist),
                            duration: t.duration,
                            ..Default::default()
                        })
                        .collect();
                    app.queue_cursor = highlighted
                        .and_then(|id| app.queue.iter().position(|t| t.id == id))
                        .unwrap_or(app.queue_cursor.min(app.queue.len().saturating_sub(1)));
                }
                Err(error) => {
                    app.queue_id.clear();
                    app.queue_details = serde_json::Value::Null;
                    app.queue.clear();
                    app.title = "Queue unavailable".into();
                    app.artist.clear();
                    app.forget_position();
                    app.elapsed_at = None;
                    app.duration = 0.0;
                    app.status = error.clone();
                    app.queue_error = error;
                }
            }
        }
        // Not the text in the box, which may already be the next search.
        Update::Search(query, result) if app.search == Search::Waiting(query.clone()) => {
            match result {
                Ok(tracks) => {
                    app.results = tracks
                        .into_iter()
                        .map(|t| TrackView {
                            uri: t.uri,
                            media: t.media,
                            title: display(t.title),
                            artist: display(t.artist),
                            ..Default::default()
                        })
                        .collect();
                    app.search = if app.results.is_empty() {
                        Search::Nothing(query)
                    } else {
                        Search::Idle
                    };
                    app.search_cursor = 0;
                    app.status = format!(
                        "Search complete · {} results (up to 50 per type)",
                        app.results.len()
                    );
                }
                Err(error) => {
                    app.results.clear();
                    app.search = Search::Failed(error.clone());
                    app.status = error;
                }
            }
        }
        Update::MediaItem { uri, item } => {
            let item = item.as_ref();
            // From 2.11 a library item event carries no favourite state (it is
            // per user now); only a real true or false changes what is shown.
            let favorite = item.and_then(|item| item["favorite"].as_bool());
            let showing_favorites = matches!(
                &app.music.page.target,
                Target::Library { favorite: true, .. }
            );
            let mut page_matched = false;
            let mut page_favorite_changed = false;
            for media in &mut app.music.page.items {
                if !matches_media(media, &uri, item) {
                    continue;
                }
                page_matched = true;
                if item.is_some() {
                    if let Some(favorite) = favorite {
                        page_favorite_changed |= media.favorite != favorite;
                        media.favorite = favorite;
                    }
                    media.in_library = true;
                } else {
                    media.in_library = false;
                }
            }
            for result in app.results.iter_mut().chain(&mut app.queue) {
                let Some(media) = &mut result.media else {
                    continue;
                };
                if !matches_media(media, &uri, item) {
                    continue;
                }
                if item.is_some() {
                    if let Some(favorite) = favorite {
                        media.favorite = favorite;
                    }
                    media.in_library = true;
                } else {
                    media.in_library = false;
                }
            }
            if let Some(current) = app.queue_details.pointer_mut("/current_item/media_item") {
                let media = Media::parse(current, "track");
                if matches_media(&media, &uri, item) {
                    if let Some(favorite) = favorite {
                        current["favorite"] = serde_json::Value::Bool(favorite);
                    }
                }
            }
            if showing_favorites
                && (page_favorite_changed || (!page_matched && favorite == Some(true)))
            {
                return Some(app.music.reload());
            }
        }
        Update::Stream(live) => app.live = live,
        Update::Artwork(art) => {
            app.artwork = art;
            app.artwork_generation = app.artwork_generation.wrapping_add(1);
        }
        // Only for what is playing now: a fetch for an item that has since
        // been replaced must not label the new one.
        // Kept while no item is known either (a failed or cleared queue
        // read): the controller does not fetch the same item again, and the
        // list is only read once the queue names that item.
        Update::Chapters { uri, chapters }
            if [uri.as_str(), ""].contains(&crate::chapters::playing_uri(&app.queue_details)) =>
        {
            app.chapters = crate::chapters::Chapters {
                uri,
                list: chapters,
            };
        }
        // The server's own clock, for the queue currently on screen.
        Update::Elapsed(queue_id, seconds) if app.queue_id == queue_id => {
            app.take_position(seconds, std::time::Instant::now());
        }
        Update::Offline(error) => {
            app.connected = false;
            app.unreachable = true;
            app.leaving = None;
            app.status = format!("Disconnected · data stale · retrying: {error}");
        }
        Update::Playlists { uri, result } => {
            if app.settings.is_some() {
                return None;
            }
            if app.menu.as_ref().is_some_and(|menu| menu.prompt.is_some()) {
                app.status = "Playlists loaded; close the menu to choose".into();
                return None;
            }
            match result {
                Ok(playlists) => {
                    let mut entries: Vec<Entry> = playlists
                        .into_iter()
                        .map(|playlist| Entry {
                            section: "Playlists",
                            label: playlist.title,
                            action: Action::AddToPlaylist {
                                playlist_id: playlist.id,
                                uri: uri.clone(),
                            },
                        })
                        .collect();
                    entries.push(Entry {
                        section: "New",
                        label: "New playlist…".into(),
                        action: Action::Prompt(Prompt {
                            label: "New playlist name".into(),
                            target: PromptTarget::CreatePlaylist { uri: Some(uri) },
                            kind: InputKind::Text,
                            value: String::new(),
                        }),
                    });
                    app.menu = Some(Menu {
                        player: app.selected_id.clone(),
                        title: "Add to playlist".into(),
                        entries,
                        cursor: 0,
                        prompt: None,
                        error: String::new(),
                        filter: String::new(),
                        filtering: false,
                        item: String::new(),
                    });
                }
                Err(error) => app.status = format!("Could not load playlists: {error}"),
            }
        }
        Update::ChapterList { uri, result } => {
            // Only the request still waited for opens a picker.
            if app.chapter_picker.as_deref() != Some(uri.as_str()) {
                return None;
            }
            app.chapter_picker = None;
            if app.settings.is_some() {
                return None;
            }
            // Never replace a menu opened while the read was out.
            if app.menu.is_some() {
                app.status = "Chapters loaded; close the menu to choose".into();
                return None;
            }
            // Only numbered chapters can be started: the server finds the
            // chapter by its number.
            let entries: Vec<Entry> = result
                .as_deref()
                .unwrap_or_default()
                .iter()
                .enumerate()
                .filter_map(|(index, chapter)| {
                    let number = chapter.position?;
                    let name = if chapter.name.is_empty() {
                        format!("Chapter {}", index + 1)
                    } else {
                        chapter.name.clone()
                    };
                    Some(Entry {
                        section: "Play from chapter",
                        label: format!("{} · {name}", crate::ui::duration(chapter.start)),
                        action: Action::PlayChapter {
                            uri: uri.clone(),
                            chapter: number,
                        },
                    })
                })
                .collect();
            match result {
                Err(error) => app.status = format!("Could not load chapters: {error}"),
                Ok(_) if entries.is_empty() => {
                    app.status = "This audiobook has no chapters to start from".into()
                }
                Ok(_) => {
                    app.menu = Some(Menu {
                        player: app.selected_id.clone(),
                        title: "Chapters".into(),
                        entries,
                        cursor: 0,
                        prompt: None,
                        error: String::new(),
                        filter: String::new(),
                        filtering: false,
                        item: String::new(),
                    });
                }
            }
        }
        Update::PlaylistEdited {
            playlist_id,
            change,
            result,
        } => {
            let done = result.is_ok();
            app.status = match result {
                Ok(()) if change == crate::playlists::Change::Remove => {
                    "Removed from the playlist".into()
                }
                Ok(()) => "Moved in the playlist".into(),
                Err(error) => format!("Playlist not changed: {error}"),
            };
            return app.music.edit_answered(&playlist_id, done);
        }
        Update::Schema(schema) => app.schema = Some(schema),
        Update::Bookmarks { uri, copy, result } => {
            // Only the request still waited for opens the list.
            if app.bookmark_picker.as_deref() != Some(uri.as_str()) {
                return None;
            }
            app.bookmark_picker = None;
            if app.settings.is_some() {
                return None;
            }
            // Never replace a menu opened while the read was out.
            if app.menu.is_some() {
                app.status = "Bookmarks loaded; close the menu to choose".into();
                return None;
            }
            match result {
                Err(error) => app.status = format!("Could not load bookmarks: {error}"),
                Ok(found) if found.is_empty() => {
                    app.status = "No bookmarks here yet; ? can add one at this position".into()
                }
                Ok(found) => {
                    app.menu = Some(crate::bookmarks::menu(app, &uri, &copy, &found));
                    app.status = "Choose a bookmark to go to it".into();
                }
            }
        }
        // Only into the pane still open for that item.
        Update::Details { uri, result } => {
            if let Some(details) = app.details.as_mut().filter(|d| d.uri == uri) {
                match result {
                    Ok(item) => details.fill(&item),
                    Err(error) => {
                        details.loading = false;
                        details.error = error;
                    }
                }
            }
        }
        Update::Transcript { uri, result } => {
            if let Some(details) = app.details.as_mut().filter(|d| d.uri == uri) {
                (details.cues, details.cues_truncated) = result
                    .as_ref()
                    .map(crate::transcript::timed_cues)
                    .unwrap_or_default();
                details.transcript = Some(match result {
                    Ok(value) => crate::transcript::Transcript::parse(&value),
                    Err(error) => crate::transcript::Transcript::Failed(error),
                });
            }
        }
        Update::Notice(text) => app.status = text,
        Update::Playlog => {
            return app.music.progress_changed(std::time::Instant::now());
        }
        _ => {}
    }
    None
}

/// A request is on its way. Its answer is usually immediate, so nothing is said
/// about it until it turns out to be slow; see `App::expire_notice`.
pub fn sent(app: &mut App, action: &Action, now: std::time::Instant) {
    app.notice = None;
    app.pending = None;
    if matches!(action, Action::Next) {
        app.skipped = Some(now);
    }
    match action {
        Action::Search(query) => {
            app.results.clear();
            app.search = Search::Waiting(query.clone());
            app.status = "Searching…".into();
        }
        Action::Browse { .. } => {
            app.status = "Browsing music · Enter opens collections; P chooses playback".into();
        }
        _ => {
            // A lost connection is worth more than what was said before it.
            if app.connected {
                app.status.clear();
            }
            // Nothing answers a refresh but the state itself.
            app.pending = (!matches!(action, Action::Refresh)).then_some(now);
        }
    }
}

/// A request the controller could not take: say so, and settle anything
/// that was waiting for its answer so it does not wait forever.
pub fn not_sent(app: &mut App, action: &Action) {
    app.status = "Busy: command not sent; try again".into();
    match action {
        Action::Search(_) => {
            app.results.clear();
            app.search = Search::Failed("Busy".into());
        }
        Action::Browse { .. } => app.music.apply(
            app.music.generation,
            Err("Busy: press r to retry loading music".into()),
        ),
        Action::LoadDetails { uri, .. } => {
            if let Some(details) = app.details.as_mut().filter(|d| d.uri == *uri) {
                details.loading = false;
                details.error = "Busy: details not loaded; close and try again".into();
            }
        }
        Action::LoadTranscript { uri, .. } => {
            if let Some(details) = app.details.as_mut().filter(|d| d.uri == *uri) {
                details.transcript = Some(crate::transcript::Transcript::Failed(
                    "Busy: press t twice to try again".into(),
                ));
            }
        }
        Action::EditPlaylist { .. } => {
            app.music.edit_answered("", false);
        }
        Action::LoadLyrics { uri, .. } => {
            if let Some(details) = app.details.as_mut().filter(|d| d.uri == *uri) {
                details.transcript = Some(crate::transcript::Transcript::Failed(
                    "Busy: close and try again".into(),
                ));
            }
        }
        _ => {}
    }
}
