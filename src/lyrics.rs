//! Lyrics of a track, read when asked for and shown in the details pane.
//!
//! `metadata/get_track_lyrics` answers `[text, lrc]`: plain lyrics, timed ones
//! in the LRC format, both, or `[null, null]`. They are turned into the shape
//! of a podcast transcript, `[text, cues]`, so reading, cleaning, limits and
//! following playback are the transcript's.

use crate::{
    details::Details,
    transcript::{LIMIT, MAX_CUES},
    ui::{Action, App},
};
use serde_json::{json, Value};

/// Open the lyrics of a track, or say why not. Returns the read to send.
pub fn open(app: &mut App, uri: &str, title: &str, kind: &str) -> Action {
    if uri.is_empty() || kind != "track" {
        app.status = "Lyrics are shown for tracks only".into();
        return Action::None;
    }
    app.details = Some(Details::lyrics(uri, title));
    Action::LoadLyrics {
        uri: uri.into(),
        title: title.into(),
    }
}

/// The lyrics of what the selected player's queue is on.
pub fn open_playing(app: &mut App) -> Action {
    let media = app.queue_details["current_item"]["media_item"].clone();
    let text = |key: &str| media[key].as_str().unwrap_or_default().to_owned();
    if text("uri").is_empty() {
        app.status = "No track is playing to show lyrics for".into();
        return Action::None;
    }
    let title = crate::text::plain(&text("name"), 300).replace('\n', " ");
    open(app, &text("uri"), &title, &text("media_type"))
}

/// The server's `[text, lrc]` answer in the shape of a transcript.
pub fn as_transcript(value: &Value) -> Value {
    let given = |index: usize| value[index].as_str().unwrap_or_default();
    let mut text = given(0);
    let mut cues = timed(given(1));
    // Files often carry timed lyrics in the tag meant for plain ones. 2.11
    // sorts that out itself; an older server passes them on as they are.
    if mostly_timed(text) {
        if cues.is_empty() {
            cues = timed(text);
        }
        text = "";
    }
    json!([text, cues])
}

/// Whether a text is LRC, not plain lyrics that mention a time somewhere.
fn mostly_timed(text: &str) -> bool {
    let (mut stamped, mut plain) = (0, 0);
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let first = line.strip_prefix('[').and_then(|rest| rest.split_once(']'));
        if first.is_some_and(|(tag, _)| seconds(tag).is_some()) {
            stamped += 1;
        } else if !is_tag(line) {
            plain += 1;
        }
    }
    stamped > plain
}

/// The timed lines of an LRC text as transcript cues, in time order. A text
/// with no timestamps has none.
fn timed(lrc: &str) -> Vec<Value> {
    let mut lines: Vec<(f64, String)> = Vec::new();
    let mut size = 0;
    for source in lrc.lines() {
        let mut rest = source.trim_start_matches('\u{feff}').trim();
        let mut starts = Vec::new();
        // A repeated line carries one timestamp for every time it is sung.
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(start) = seconds(tag) else { break };
            starts.push(start);
            rest = after.trim_start();
        }
        let words = without_word_times(rest);
        if starts.is_empty() {
            // The rest of a line that was broken in two. Before the first
            // timestamp are only tags such as `[ar:…]`.
            if let Some((_, last)) = lines.last_mut().filter(|_| !words.is_empty()) {
                if !is_tag(&words) {
                    last.push(' ');
                    last.push_str(&words);
                }
            }
            continue;
        }
        for start in starts {
            // More than fits is kept, so the transcript sees it was cut, but
            // a long line sung many times must not multiply.
            if lines.len() > MAX_CUES || size > LIMIT + 1 {
                break;
            }
            size += words.chars().count() + 1;
            lines.push((start, words.clone()));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ends: Vec<Option<f64>> = (1..=lines.len())
        .map(|next| lines.get(next).map(|(start, _)| *start))
        .collect();
    lines
        .iter()
        .zip(ends)
        .enumerate()
        // A timestamp with no words ends the line before it.
        .filter(|(_, ((_, words), _))| !words.is_empty())
        .map(|(index, ((start, words), end))| {
            let silent = lines
                .get(index + 1)
                .is_some_and(|(_, words)| words.is_empty());
            json!({"start": start, "end": end.filter(|_| silent), "text": words})
        })
        .collect()
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss:xx` in seconds.
fn seconds(stamp: &str) -> Option<f64> {
    let digits = |text: &str, most: usize| {
        ((1..=most).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse::<u32>().ok())
            .flatten()
    };
    let (minutes, rest) = stamp.trim().split_once(':')?;
    let (whole, fraction) = match rest.split_once(['.', ':']) {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (rest, None),
    };
    let whole = digits(whole, 2).filter(|seconds| *seconds < 60)?;
    let part = match fraction {
        Some(text) => f64::from(digits(text, 3)?) / 10f64.powi(text.len() as i32),
        None => 0.0,
    };
    Some(f64::from(digits(minutes, 3)?) * 60.0 + f64::from(whole) + part)
}

/// Whether a line without a timestamp is an LRC tag, such as `[by:Someone]`.
fn is_tag(line: &str) -> bool {
    line.strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .and_then(|tag| tag.split_once(':'))
        .is_some_and(|(name, _)| {
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'#')
        })
}

/// A line without the `<mm:ss.xx>` marks some files put before each word.
fn without_word_times(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        // A mark is short, so only its own length is ever searched.
        let mark = rest
            .bytes()
            .take(12)
            .position(|b| b == b'>')
            .filter(|end| seconds(&rest[1..*end]).is_some());
        match mark {
            Some(end) => rest = &rest[end + 1..],
            None => {
                out.push('<');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
