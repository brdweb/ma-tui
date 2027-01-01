//! Album art for the item that is playing.
//!
//! Music Assistant serves artwork from `/imageproxy/<id>?size=&fmt=`, which
//! needs no credentials and resizes server-side, so the client asks for a small
//! image rather than fetching a full-size cover to throw most of it away. The
//! allowed sizes are fixed by the server (`controllers/metadata/constants.py`:
//! 0, 80, 160, 256, 512, 1024) and `fmt=jpg` is requested so only one decoder
//! is needed.
//!
//! Drawing uses half-block characters: the upper half takes the foreground
//! colour and the lower half the background, so one cell carries two pixels.
//! That is coarse — a panel of `n` columns is `n` pixels wide — but it composes
//! with the rest of the interface as ordinary styled cells. Terminal graphics
//! protocols are sharper, but they write bytes the cell renderer does not know
//! about and then have to fight it for the region on every redraw.

use anyhow::{anyhow, Result};
use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};

/// Sizes the image proxy will serve. Anything else is rejected by the server.
const SIZES: [u16; 5] = [80, 160, 256, 512, 1024];

/// A decoded cover, kept at whatever size the server returned.
#[derive(Clone, PartialEq, Eq)]
pub struct Art {
    width: usize,
    height: usize,
    /// Row-major RGB, three bytes per pixel.
    pixels: Vec<u8>,
}

impl std::fmt::Debug for Art {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Art({}x{})", self.width, self.height)
    }
}

impl Art {
    /// Decode a JPEG cover. Anything that is not one is simply not shown.
    pub fn decode(jpeg: &[u8]) -> Result<Self> {
        let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(jpeg));
        decoder
            .decode_headers()
            .map_err(|_| anyhow!("Unreadable album art"))?;
        let (width, height) = decoder
            .dimensions()
            .ok_or_else(|| anyhow!("Album art has no dimensions"))?;
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err(anyhow!("Album art is not a usable size"));
        }
        let pixels = decoder
            .decode()
            .map_err(|_| anyhow!("Unreadable album art"))?;
        let pixels = match pixels.len() / (width * height) {
            3 => pixels,
            // A greyscale cover decodes to one channel; widen it rather than
            // refusing to show it.
            1 => pixels.iter().flat_map(|v| [*v, *v, *v]).collect(),
            _ => return Err(anyhow!("Unsupported album art format")),
        };
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// The pixel covering a point in the source, by area average, so shrinking
    /// a cover does not reduce it to whichever pixels happened to be sampled.
    fn block(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Color {
        let (x1, y1) = (
            x1.max(x0 + 1).min(self.width),
            y1.max(y0 + 1).min(self.height),
        );
        let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
        for y in y0..y1 {
            for x in x0..x1 {
                let offset = (y * self.width + x) * 3;
                if let Some(pixel) = self.pixels.get(offset..offset + 3) {
                    r += pixel[0] as u32;
                    g += pixel[1] as u32;
                    b += pixel[2] as u32;
                    n += 1;
                }
            }
        }
        if n == 0 {
            return Color::Reset;
        }
        Color::Rgb((r / n) as u8, (g / n) as u8, (b / n) as u8)
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Export row-major RGBA pixels, area-downscaling if either side exceeds
    /// `max_side` while preserving aspect ratio.
    pub fn notification_rgba(&self, max_side: usize) -> Option<(u32, u32, Vec<u8>)> {
        if self.width == 0 || self.height == 0 || max_side == 0 {
            return None;
        }
        let expected = self.width.checked_mul(self.height)?.checked_mul(3)?;
        if self.pixels.len() != expected {
            return None;
        }
        if self.width <= max_side && self.height <= max_side {
            let mut rgba = Vec::with_capacity(self.width.checked_mul(self.height)?.checked_mul(4)?);
            for rgb in self.pixels.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            return Some((
                u32::try_from(self.width).ok()?,
                u32::try_from(self.height).ok()?,
                rgba,
            ));
        }
        let (width, height) = if self.width >= self.height {
            let h = ((self.height as u128 * max_side as u128 + (self.width as u128 / 2))
                / self.width as u128)
                .max(1) as usize;
            (max_side, h)
        } else {
            let w = ((self.width as u128 * max_side as u128 + (self.height as u128 / 2))
                / self.height as u128)
                .max(1) as usize;
            (w, max_side)
        };
        let mut rgba = Vec::with_capacity(width.checked_mul(height)?.checked_mul(4)?);
        let span = |n: usize, of: usize, total: usize| {
            (
                n * total / of,
                ((n + 1) * total / of).max(n * total / of + 1),
            )
        };
        for y in 0..height {
            let (y0, y1) = span(y, height, self.height);
            for x in 0..width {
                let (x0, x1) = span(x, width, self.width);
                match self.block(x0, y0, x1, y1) {
                    Color::Rgb(r, g, b) => rgba.extend_from_slice(&[r, g, b, 255]),
                    _ => rgba.extend_from_slice(&[0, 0, 0, 255]),
                }
            }
        }
        Some((
            u32::try_from(width).ok()?,
            u32::try_from(height).ok()?,
            rgba,
        ))
    }

    /// Render into `columns` by `rows` cells. Each cell is one pixel wide and
    /// two tall, so a square cover wants twice as many columns as rows.
    pub fn half_blocks(&self, columns: u16, rows: u16) -> Vec<Line<'static>> {
        let (columns, rows) = (columns as usize, rows as usize);
        let mut lines = Vec::with_capacity(rows);
        if columns == 0 || rows == 0 {
            return lines;
        }
        let span = |n: usize, of: usize, total: usize| {
            (
                n * total / of,
                ((n + 1) * total / of).max(n * total / of + 1),
            )
        };
        for row in 0..rows {
            let mut cells = Vec::with_capacity(columns);
            for column in 0..columns {
                let (x0, x1) = span(column, columns, self.width);
                // Two pixel rows per cell: the upper half is drawn, the lower
                // half is the cell's own background showing through.
                let (top, bottom) = (row * 2, row * 2 + 1);
                let (y0, y1) = span(top, rows * 2, self.height);
                let (y2, y3) = span(bottom, rows * 2, self.height);
                cells.push(Span::styled(
                    "▀",
                    Style::default()
                        .fg(self.block(x0, y0, x1, y1))
                        .bg(self.block(x0, y2, x1, y3)),
                ));
            }
            lines.push(Line::from(cells));
        }
        lines
    }
}

/// Colours per channel in the fixed palette sixel output quantizes to. A 6x6x6
/// cube is 216 colours, enough for a cover and small enough to emit inline
/// without the cost and complexity of building a palette per image.
const CUBE: usize = 6;

impl Art {
    /// Encode as sixel at a pixel size, for a terminal that draws bitmaps.
    ///
    /// Sixel packs six vertical pixels into one character, one band at a time,
    /// emitting each colour's pixels across the whole band before moving on.
    /// Colours are quantized to a fixed 6x6x6 cube, so no palette has to be
    /// derived from the image or agreed with the terminal.
    pub fn sixel(&self, width: u16, height: u16) -> String {
        let (width, height) = (width.max(1) as usize, height.max(1) as usize);
        let mut out = String::with_capacity(width * height / 2);
        // P1=7 is a 1:1 pixel aspect: the original spec reads 0 as 2:1, which
        // stretches the image on a terminal that honours it over the raster
        // attributes. P2=1 leaves unset pixels alone rather than painting them
        // as background. The raster attributes then give the size to reserve.
        out.push_str(&format!("\x1bP7;1;0q\"1;1;{width};{height}"));
        for index in 0..CUBE * CUBE * CUBE {
            let (r, g, b) = (index / (CUBE * CUBE), (index / CUBE) % CUBE, index % CUBE);
            // Sixel colour components are percentages, not bytes.
            let percent = |v: usize| v * 100 / (CUBE - 1);
            out.push_str(&format!(
                "#{index};2;{};{};{}",
                percent(r),
                percent(g),
                percent(b)
            ));
        }
        // One index per pixel, resampled once rather than per band.
        let mut cells = vec![0u16; width * height];
        let span = |n: usize, of: usize, total: usize| {
            (
                n * total / of,
                ((n + 1) * total / of).max(n * total / of + 1),
            )
        };
        for y in 0..height {
            let (y0, y1) = span(y, height, self.height);
            for x in 0..width {
                let (x0, x1) = span(x, width, self.width);
                let Color::Rgb(r, g, b) = self.block(x0, y0, x1, y1) else {
                    continue;
                };
                let step = |v: u8| (v as usize * (CUBE - 1) + 127) / 255;
                cells[y * width + x] = (step(r) * CUBE * CUBE + step(g) * CUBE + step(b)) as u16;
            }
        }
        for band in 0..height.div_ceil(6) {
            let rows = (band * 6..((band + 1) * 6).min(height)).collect::<Vec<_>>();
            let mut used: Vec<u16> = rows
                .iter()
                .flat_map(|y| cells[y * width..(y + 1) * width].iter().copied())
                .collect();
            used.sort_unstable();
            used.dedup();
            for colour in used {
                out.push_str(&format!("#{colour}"));
                // Run-length encode the band for this colour.
                let (mut run, mut previous) = (0usize, u8::MAX);
                for x in 0..width {
                    let mut bits = 0u8;
                    for (offset, y) in rows.iter().enumerate() {
                        if cells[y * width + x] == colour {
                            bits |= 1 << offset;
                        }
                    }
                    let symbol = b'?' + bits;
                    if symbol == previous {
                        run += 1;
                        continue;
                    }
                    emit(&mut out, previous, run);
                    (previous, run) = (symbol, 1);
                }
                emit(&mut out, previous, run);
                out.push('$');
            }
            out.push('-');
        }
        out.push_str("\x1b\\");
        out
    }
}

/// The one image this program places, so a new cover replaces the last and
/// deleting it leaves any other program's images alone.
const KITTY_IMAGE: u32 = 0x4d41_5455;

/// Take the cover off a terminal that drew it with the kitty protocol. Those
/// images sit above the text, so writing over their cells does not remove them.
pub fn kitty_delete() -> String {
    format!("\x1b_Ga=d,d=I,i={KITTY_IMAGE},q=2\x1b\\")
}

impl Art {
    /// Encode for the kitty graphics protocol, in full colour, at a pixel size
    /// that the terminal fits to `columns` by `rows` cells.
    ///
    /// The cover is reduced here so what is sent is no larger than what is
    /// shown. `q=2` stops the terminal answering, because the reply would
    /// arrive as keystrokes, and `C=1` leaves the cursor where it is.
    pub fn kitty(&self, (width, height): (u16, u16), columns: u16, rows: u16) -> String {
        use base64::Engine;
        // Enlarging is left to the terminal, which does it better.
        let width = (width.max(1) as usize).min(self.width);
        let height = (height.max(1) as usize).min(self.height);
        let mut pixels = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let (y0, y1) = (y * self.height / height, (y + 1) * self.height / height);
            for x in 0..width {
                let (x0, x1) = (x * self.width / width, (x + 1) * self.width / width);
                let Color::Rgb(r, g, b) = self.block(x0, y0, x1, y1) else {
                    unreachable!("a block inside the image always has pixels");
                };
                pixels.extend_from_slice(&[r, g, b]);
            }
        }
        let data = base64::engine::general_purpose::STANDARD.encode(&pixels);
        let mut out = String::with_capacity(data.len() + data.len() / 256 + 128);
        // The protocol caps a chunk at 4096 bytes; only the first describes it.
        let mut chunks = data.as_bytes().chunks(4096).peekable();
        let mut control =
            format!("a=T,f=24,i={KITTY_IMAGE},s={width},v={height},c={columns},r={rows},C=1,q=2,");
        while let Some(chunk) = chunks.next() {
            let more = u8::from(chunks.peek().is_some());
            out.push_str(&format!("\x1b_G{control}m={more};"));
            out.extend(chunk.iter().map(|byte| *byte as char));
            out.push_str("\x1b\\");
            control = "q=2,".into();
        }
        out
    }
}

/// A run of one sixel character, using the repeat introducer when it pays.
fn emit(out: &mut String, symbol: u8, run: usize) {
    if run == 0 || symbol == u8::MAX {
        return;
    }
    let symbol = symbol as char;
    if run > 3 {
        out.push_str(&format!("!{run}{symbol}"));
    } else {
        for _ in 0..run {
            out.push(symbol);
        }
    }
}

/// A test pattern, for checking what a terminal actually does with sixel
/// without needing a server or a cover: four flat quadrants with a diagonal
/// through them. Wrong colours, a stretched square or banding are all visible
/// at a glance.
pub fn test_pattern(size: usize) -> Art {
    let mut pixels = Vec::with_capacity(size * size * 3);
    for y in 0..size {
        for x in 0..size {
            let (left, top) = (x < size / 2, y < size / 2);
            let rgb = if x.abs_diff(y) < size / 16 {
                [255, 255, 255]
            } else {
                match (left, top) {
                    (true, true) => [220, 40, 40],
                    (false, true) => [40, 180, 60],
                    (true, false) => [50, 90, 220],
                    (false, false) => [230, 190, 40],
                }
            };
            pixels.extend_from_slice(&rgb);
        }
    }
    Art {
        width: size,
        height: size,
        pixels,
    }
}

/// What a terminal says it can draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Support {
    pub kitty: bool,
    pub sixel: bool,
}

/// Read a terminal's answers to the two questions `probe` asks.
pub fn parse_support(reply: &[u8]) -> Support {
    let reply = String::from_utf8_lossy(reply);
    // Device attributes look like ESC [ ? 62 ; 1 ; 4 ; 6 c.
    let attributes = reply.rsplit_once("\x1b[?").map_or("", |(_, rest)| rest);
    Support {
        kitty: reply.contains("\x1b_Gi=31;OK"),
        sixel: attributes
            .trim_end_matches('c')
            .split(';')
            .any(|attribute| attribute.trim() == "4"),
    }
}

/// Ask the terminal itself what it draws, rather than guessing from TERM —
/// which does not answer the question: foot draws sixel and is commonly
/// configured to report `xterm-256color`, and a terminal that reports
/// `xterm-256color` and cannot draw sixel is just as common.
///
/// The first question is a kitty graphics query, which only a terminal with
/// that protocol answers. Primary Device Attributes follows: the terminal
/// replies with a list of what it supports, in which 4 is sixel graphics. Every
/// terminal answers it, so its reply also marks the end of the first one and
/// the timeout is insurance rather than the expected path. The replies are read
/// before the interface starts, so they cannot be mistaken for keystrokes. The
/// answer is a property of the terminal, so it is asked once.
pub fn probe() -> Support {
    use std::io::{IsTerminal, Read, Write};
    static ANSWER: std::sync::OnceLock<Support> = std::sync::OnceLock::new();
    *ANSWER.get_or_init(|| {
        if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
            return Support::default();
        }
        // The reply arrives unbuffered and unechoed only in raw mode.
        let already_raw = crossterm::terminal::is_raw_mode_enabled().unwrap_or(false);
        if !already_raw && crossterm::terminal::enable_raw_mode().is_err() {
            return Support::default();
        }
        let reply = (|| {
            let mut out = std::io::stdout();
            out.write_all(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c")
                .ok()?;
            out.flush().ok()?;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut reply = Vec::new();
                let mut byte = [0u8; 1];
                let mut stdin = std::io::stdin();
                // The attributes end at `c`, which a graphics error may also
                // contain; the cap is a guard, not a limit.
                while reply.len() < 512 {
                    match stdin.read(&mut byte) {
                        Ok(1) => {
                            reply.push(byte[0]);
                            if byte[0] == b'c' && reply.windows(3).any(|w| w == b"\x1b[?") {
                                break;
                            }
                        }
                        _ => break,
                    }
                }
                let _ = tx.send(reply);
            });
            rx.recv_timeout(std::time::Duration::from_millis(400)).ok()
        })();
        if !already_raw {
            let _ = crossterm::terminal::disable_raw_mode();
        }
        reply.map_or_else(Support::default, |reply| parse_support(&reply))
    })
}

/// The size of one character cell in pixels, which real images need and half
/// blocks do not. A terminal that does not report it cannot be drawn into this way.
pub fn cell_pixels() -> Option<(u16, u16)> {
    let size = crossterm::terminal::window_size().ok()?;
    let (width, height) = (
        size.width.checked_div(size.columns)?,
        size.height.checked_div(size.rows)?,
    );
    (width > 0 && height > 0).then_some((width, height))
}

/// How a cover reaches the screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
    /// Styled cells, two pixels each.
    #[default]
    Blocks,
    Sixel,
    Kitty,
}

impl Renderer {
    /// Whether it writes pixels the cell renderer knows nothing about.
    pub fn draws_pixels(self) -> bool {
        self != Self::Blocks
    }

    /// The cover size worth asking the server for. Half blocks are averaged
    /// down on every frame and never use more than the smallest one.
    pub fn source_size(self) -> u16 {
        if self.draws_pixels() {
            512
        } else {
            80
        }
    }
}

/// The renderer for a setting with the reason for it, so a terminal that cannot
/// be drawn into can say which part failed rather than silently looking worse
/// than it should. `kitty`, `sixel` and `blocks` in the configuration settle it
/// outright for a terminal whose answer is wrong.
pub fn renderer(setting: crate::config::AlbumArt) -> (Renderer, &'static str) {
    use crate::config::AlbumArt;
    use Renderer::{Blocks, Kitty, Sixel};
    match setting {
        AlbumArt::Kitty => (
            Kitty,
            "kitty graphics, because the configuration asks for it",
        ),
        AlbumArt::Sixel => (Sixel, "sixel, because the configuration asks for it"),
        AlbumArt::Blocks => (Blocks, "half blocks, because the configuration asks for it"),
        AlbumArt::Off => (Blocks, "nothing: album art is turned off"),
        AlbumArt::Auto => {
            // A multiplexer sits between this program and the terminal drawing
            // the pixels, and mostly does not forward them. It also rewrites
            // TERM, so the terminal underneath cannot be recognised anyway.
            if std::env::var_os("TMUX").is_some() {
                return (Blocks, "half blocks: running inside tmux");
            }
            if std::env::var_os("ZELLIJ").is_some() {
                return (Blocks, "half blocks: running inside zellij");
            }
            if cell_pixels().is_none() {
                return (
                    Blocks,
                    "half blocks: this terminal reports no pixel cell size",
                );
            }
            // Kitty first: a terminal with both draws it in full colour.
            match probe() {
                Support { kitty: true, .. } => {
                    (Kitty, "kitty graphics: this terminal says it draws them")
                }
                Support { sixel: true, .. } => (Sixel, "sixel: this terminal says it draws sixel"),
                _ => (
                    Blocks,
                    "half blocks: this terminal reports neither kitty graphics nor sixel",
                ),
            }
        }
    }
}

/// The cells a square cover fills inside `columns` by `rows`. Terminal cells
/// are rarely exactly twice as tall as wide, so the real size is used when the
/// terminal reports one.
pub fn square(columns: u16, rows: u16, cell: Option<(u16, u16)>) -> (u16, u16) {
    let (width, height) = cell.map_or((1, 2), |(w, h)| (w.max(1) as u32, h.max(1) as u32));
    let fit = |n: u16, from: u32, to: u32| ((n as u32 * from + to / 2) / to).max(1) as u16;
    let wanted = fit(rows, height, width);
    if wanted <= columns {
        (wanted, rows)
    } else {
        (columns, fit(columns, width, height).min(rows))
    }
}

/// How to request a cover from Music Assistant's `/imageproxy`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Short alphanumeric proxy id served at `/imageproxy/<id>`.
    ProxyId(String),
    /// Standard `MediaItemImage` path + provider served at `/imageproxy?path=...&provider=...`.
    Path { path: String, provider: String },
}

/// The proxy URL for a cover, asking for the smallest served size that has at
/// least `pixels` a side.
pub fn url(server: &str, proxy_id: &str, pixels: u16) -> Result<String> {
    source_url(server, &Source::ProxyId(proxy_id.to_owned()), pixels)
}

/// The `/imageproxy` URL for any supported [`Source`].
pub fn source_url(server: &str, source: &Source, pixels: u16) -> Result<String> {
    let mut url = url::Url::parse(server).map_err(|_| anyhow!("Invalid server URL"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(anyhow!("Invalid server URL"));
    }
    let size = SIZES
        .iter()
        .find(|size| **size >= pixels)
        .copied()
        .unwrap_or(1024);
    let base_path = url.path().trim_end_matches('/').to_owned();
    match source {
        Source::ProxyId(proxy_id) => {
            if proxy_id.is_empty() || !proxy_id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(anyhow!("Invalid artwork id"));
            }
            url.set_path(&format!("{base_path}/imageproxy/{proxy_id}"));
            url.set_query(Some(&format!("size={size}&fmt=jpeg")));
        }
        Source::Path { path, provider } => {
            if path.trim().is_empty() || provider.trim().is_empty() {
                return Err(anyhow!("Invalid artwork source"));
            }
            url.set_path(&format!("{base_path}/imageproxy"));
            url.query_pairs_mut()
                .clear()
                .append_pair("path", path)
                .append_pair("provider", provider)
                .append_pair("size", &size.to_string())
                .append_pair("fmt", "jpeg");
        }
    }
    Ok(url.into())
}

fn image_proxy_id(image: &serde_json::Value) -> Option<Source> {
    image["proxy_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(|id| Source::ProxyId(id.to_owned()))
}

fn image_path(image: &serde_json::Value) -> Option<Source> {
    let path = image["path"].as_str().filter(|s| !s.trim().is_empty())?;
    let provider = image["provider"]
        .as_str()
        .filter(|s| !s.trim().is_empty())?;
    Some(Source::Path {
        path: path.to_owned(),
        provider: provider.to_owned(),
    })
}

fn from_images(
    images: &serde_json::Value,
    extract: fn(&serde_json::Value) -> Option<Source>,
) -> Option<Source> {
    let list = images.as_array()?;
    list.iter()
        .find(|img| img["type"].as_str() == Some("thumb"))
        .and_then(extract)
        .or_else(|| list.iter().find_map(extract))
}

fn search_slots(
    item: &serde_json::Value,
    extract: fn(&serde_json::Value) -> Option<Source>,
) -> Option<Source> {
    from_images(&item["media_item"]["metadata"]["images"], extract)
        .or_else(|| extract(&item["media_item"]["image"]))
        .or_else(|| from_images(&item["media_item"]["album"]["metadata"]["images"], extract))
        .or_else(|| extract(&item["media_item"]["album"]["image"]))
        .or_else(|| {
            from_images(
                &item["media_item"]["podcast"]["metadata"]["images"],
                extract,
            )
        })
        .or_else(|| extract(&item["media_item"]["podcast"]["image"]))
        .or_else(|| from_images(&item["metadata"]["images"], extract))
        .or_else(|| extract(&item["image"]))
}

/// The cover for a queue item, wherever the server put it. Always prefers a
/// `proxy_id` across all slots (canonical on Music Assistant 2.11+) before
/// falling back to `path` + `provider`.
pub fn source(item: &serde_json::Value) -> Option<Source> {
    search_slots(item, image_proxy_id).or_else(|| search_slots(item, image_path))
}

/// The cover proxy id for a queue item, when the server provides one.
pub fn proxy_id(item: &serde_json::Value) -> Option<String> {
    match source(item) {
        Some(Source::ProxyId(id)) => Some(id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: usize, height: usize) -> Art {
        Art {
            width,
            height,
            pixels: vec![128; width * height * 3],
        }
    }

    #[test]
    fn notification_rgba_preserves_aspect_ratio_and_odd_sizes() {
        let (w, h, data) = solid(512, 256).notification_rgba(256).unwrap();
        assert_eq!((w, h, data.len()), (256, 128, 256 * 128 * 4));

        let (w, h, data) = solid(256, 512).notification_rgba(256).unwrap();
        assert_eq!((w, h, data.len()), (128, 256, 128 * 256 * 4));

        let (w, h, data) = solid(15, 17).notification_rgba(256).unwrap();
        assert_eq!((w, h, data.len()), (15, 17, 15 * 17 * 4));
    }

    #[test]
    fn resolves_path_and_provider_images_when_proxy_id_is_absent() {
        let item = serde_json::json!({
            "image": {
                "type": "thumb",
                "path": "https://cdn.example.com/cover.jpg",
                "provider": "pinepods",
                "remotely_accessible": true
            }
        });
        let found = source(&item).unwrap();
        assert_eq!(
            found,
            Source::Path {
                path: "https://cdn.example.com/cover.jpg".into(),
                provider: "pinepods".into(),
            }
        );
        let built = source_url("http://ma.local:8095", &found, 512).unwrap();
        assert_eq!(
            built,
            "http://ma.local:8095/imageproxy?path=https%3A%2F%2Fcdn.example.com%2Fcover.jpg&provider=pinepods&size=512&fmt=jpeg"
        );

        // A proxy_id in a later slot wins over a path+provider-only entry in an earlier slot.
        let mixed = serde_json::json!({
            "media_item": {
                "metadata": {
                    "images": [
                        {"type": "thumb", "path": "local.png", "provider": "pinepods"}
                    ]
                }
            },
            "image": {
                "type": "thumb",
                "proxy_id": "deadbeef01234567"
            }
        });
        assert_eq!(
            source(&mixed),
            Some(Source::ProxyId("deadbeef01234567".into()))
        );

        // Prefers thumb over fanart in metadata.images and falls back to podcast cover.
        let episode = serde_json::json!({
            "media_item": {
                "podcast": {
                    "metadata": {
                        "images": [
                            {"type": "fanart", "path": "https://cdn.example.com/bg.jpg", "provider": "pinepods"},
                            {"type": "thumb", "path": "https://cdn.example.com/pod.jpg", "provider": "pinepods"}
                        ]
                    }
                }
            }
        });
        assert_eq!(
            source(&episode),
            Some(Source::Path {
                path: "https://cdn.example.com/pod.jpg".into(),
                provider: "pinepods".into(),
            })
        );
    }
}
