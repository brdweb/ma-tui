use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// How the spectrum is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Spectrum {
    /// Braille cells carry 2x4 dots each, so the bars resolve four times finer
    /// than the character grid allows. Needs a font covering U+2800-28FF, which
    /// every Nerd Font and most monospace fonts do.
    #[default]
    Braille,
    /// Eighth-height blocks: coarser, but drawn with characters every font has.
    Blocks,
    /// Not at all, which leaves its room to the player and redraws less.
    Off,
}

/// How the screen is arranged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Bordered panes arranged like the original classic layout (big player on
    /// top, players and queue on the left, browser on the right).
    #[default]
    Classic,
    /// Bordered panes: a library sidebar, one table with a line per item, and
    /// a play bar at the bottom.
    Panes,
    /// User-defined pane tree from `custom_layout`.
    Custom,
}

/// What Enter and a double-click do with something that plays rather than opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackAction {
    /// Ask, with everything that can be done with it.
    #[default]
    Menu,
    /// Replace the queue with it.
    Play,
    /// In an album or playlist, replace the queue with it and all that follows.
    /// Anywhere else, `Play`.
    PlayFromHere,
    PlayNext,
    AddToQueue,
}

/// What this computer asks the server to send it, where it has the choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamFormat {
    /// Uncompressed, 16-bit first.
    #[default]
    Pcm16,
    /// Uncompressed, 24-bit first.
    Pcm24,
    /// Losslessly compressed, 24-bit first.
    Flac,
    /// Lossy, for a slow network.
    Opus,
}

/// How MA-TUI says which music provider an item comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Its name in a column (or beside details), or the code where there is no room.
    #[default]
    Column,
    /// Two coloured letters in front of the title.
    Code,
    Off,
}

/// How album art is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AlbumArt {
    /// Whichever of kitty graphics and sixel the terminal says it draws, and
    /// half blocks otherwise. The settings below override its answer.
    #[default]
    Auto,
    /// Real pixels in full colour, for a terminal with kitty's protocol.
    Kitty,
    /// Real pixels, for a terminal that speaks sixel.
    Sixel,
    /// Two pixels per cell, drawn as ordinary styled cells. Works anywhere.
    Blocks,
    Off,
}

impl AlbumArt {
    /// Whether any cover is wanted at all.
    pub fn enabled(self) -> bool {
        self != Self::Off
    }
}

/// What the library starts with, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryEntry {
    ContinueListening,
    UnplayedPodcasts,
    RecentlyAdded,
    RecentlyPlayed,
    Playlists,
    Albums,
    Artists,
    Tracks,
    Radio,
    Podcasts,
    Audiobooks,
    FavoriteTracks,
    FavoriteAlbums,
    FavoriteArtists,
    FavoritePlaylists,
    FavoriteRadio,
    MusicProviders,
}

impl LibraryEntry {
    pub const ALL: [Self; 17] = [
        Self::ContinueListening,
        Self::UnplayedPodcasts,
        Self::RecentlyAdded,
        Self::RecentlyPlayed,
        Self::Playlists,
        Self::Albums,
        Self::Artists,
        Self::Tracks,
        Self::Radio,
        Self::Podcasts,
        Self::Audiobooks,
        Self::FavoriteTracks,
        Self::FavoriteAlbums,
        Self::FavoriteArtists,
        Self::FavoritePlaylists,
        Self::FavoriteRadio,
        Self::MusicProviders,
    ];
}

/// Non-secret settings. Access tokens are read separately from MA_TUI_TOKEN.
#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: String,
    #[serde(default)]
    pub player_id: String,
    pub player_name: String,
    pub device_id: Option<String>,
    /// Requested output frames per channel; omitted to use the backend default.
    pub output_buffer_frames: Option<u32>,
    pub local_playback: bool,
    pub stream_format: StreamFormat,
    pub volume: u8,
    /// Start with the last volume instead, once there is one.
    pub remember_volume: bool,
    /// Switch to `blocks` if the terminal font has no braille glyphs.
    pub spectrum: Spectrum,
    /// Draw the progress bar with braille dots instead of a plain bar.
    pub braille_seek_bar: bool,
    /// Show transport buttons in the player bar (clickable when mouse is on).
    pub player_buttons: bool,
    /// Show album art, where the terminal and the server can both supply it.
    pub album_art: AlbumArt,
    pub layout: Layout,
    /// User-defined pane layout tree used when `layout = "custom"`.
    pub custom_layout: Option<crate::layout::LayoutNode>,
    pub source: Source,
    /// Name the keys at the bottom of the screen. Off leaves one status line.
    pub key_hints: bool,
    /// Ask before `q` quits.
    pub confirm_quit: bool,
    /// Show confirmations and text prompts as centered modal pop-ups.
    pub modal_popups: bool,
    /// Check GitHub once a day for a newer MA-TUI release.
    pub check_updates: bool,
    /// Take clicks and the wheel. Selecting text then needs Shift held.
    pub mouse: bool,
    pub track_action: TrackAction,
    /// Entries the library leaves out.
    pub library_hidden: Vec<LibraryEntry>,
    /// Expose playback to desktop media keys and bars over D-Bus.
    pub mpris: bool,
    /// Show a desktop notification when the playing track changes.
    pub notifications: bool,
    /// Show audio file format and DSP signal path in the player.
    pub audio_details: bool,
    /// Custom keyboard shortcuts, only storing keys that differ from defaults.
    #[serde(default, skip_serializing_if = "crate::keys::Keymap::is_default")]
    pub keys: crate::keys::Keymap,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: "http://localhost:8095".into(),
            player_id: format!("ma-tui-{}", uuid::Uuid::new_v4()),
            player_name: "MA-TUI".into(),
            device_id: None,
            output_buffer_frames: None,
            local_playback: false,
            stream_format: StreamFormat::default(),
            volume: 50,
            remember_volume: false,
            spectrum: Spectrum::default(),
            braille_seek_bar: false,
            player_buttons: false,
            album_art: AlbumArt::default(),
            layout: Layout::default(),
            custom_layout: None,
            source: Source::default(),
            key_hints: true,
            confirm_quit: false,
            modal_popups: true,
            check_updates: true,
            mouse: false,
            track_action: TrackAction::default(),
            library_hidden: Vec::new(),
            mpris: true,
            notifications: false,
            audio_details: true,
            keys: crate::keys::Keymap::default(),
        }
    }
}

impl Config {
    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let text = toml::to_string_pretty(self)?;
        Self::parse(&text)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new("."));
        std::fs::create_dir_all(parent)?;
        let temp = parent.join(format!(".ma-tui-{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| -> Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&temp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&temp, path)?;
            std::fs::File::open(parent)?.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(temp);
        }
        result.map_err(|_| anyhow::anyhow!("Could not save connection settings"))
    }

    pub fn parse(text: &str) -> Result<Self> {
        // Do not echo TOML input: users may accidentally paste a credential.
        let value: Self = toml::from_str(text)
            .map_err(|_| anyhow::anyhow!("Invalid configuration TOML or unknown setting"))?;
        if value.volume > 100 {
            bail!("Volume must be between 0 and 100");
        }
        if value
            .output_buffer_frames
            .is_some_and(|frames| !(256..=8192).contains(&frames))
        {
            bail!("Output buffer frames must be between 256 and 8192");
        }
        if let Some(tree) = &value.custom_layout {
            tree.validate()?;
        }
        value.keys.check()?;
        let url =
            url::Url::parse(&value.server).map_err(|_| anyhow::anyhow!("Invalid server URL"))?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            bail!("Server must be an HTTP(S) base URL without credentials, query, or fragment");
        }
        if value.player_id.trim().is_empty() || value.player_name.trim().is_empty() {
            bail!("Player identity and name cannot be empty");
        }
        Ok(value)
    }
}
