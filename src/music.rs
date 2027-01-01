//! Music navigation, kept separate from explicit server actions.
use crate::{
    api::ApiClient,
    config::LibraryEntry,
    ui::{Action, App, Focus},
};
use anyhow::{anyhow, Result};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
    Frame,
};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const PAGE_SIZE: usize = 100;
/// The first API schema whose library listings take `sort_field` and
/// `sort_direction` (2.11.0b5); `order_by` is deprecated from then on.
pub const SORT_FIELDS_SCHEMA: u32 = 91;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Home,
    Library {
        kind: Kind,
        offset: usize,
        favorite: bool,
        search: Option<String>,
        order: Order,
    },
    Album {
        id: String,
        provider: String,
    },
    Playlist {
        id: String,
        provider: String,
    },
    Artist {
        id: String,
        provider: String,
    },
    ArtistTracks {
        id: String,
        provider: String,
    },
    /// Albums of others that a library artist has a track on, newest first.
    AppearsOn {
        id: String,
        provider: String,
    },
    /// A podcast's episodes, newest first, a page at a time. An audiobook is
    /// not a folder: it is one playable item, and its chapters come from the
    /// full item (`crate::chapters`).
    Podcast {
        id: String,
        provider: String,
        offset: usize,
    },
    /// Server-maintained shelves keep listening activity current without UI state.
    InProgress,
    RecentlyAdded,
    RecentlyPlayed,
    /// Every episode not yet finished, across every subscribed show. This one
    /// the server does not keep: it has to be assembled here.
    UnplayedEpisodes,
    Providers {
        path: Option<String>,
    },
}

/// Server-supported library orders, so the browser never sends an invented key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Name,
    RecentlyAdded,
    LastPlayed,
    MostPlayed,
    Year,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Playlists,
    Albums,
    Artists,
    Tracks,
    Radio,
    Podcasts,
    Audiobooks,
}
impl Kind {
    /// MA derives the command base from the media type: `music/<type>s/…`.
    fn endpoint(self) -> &'static str {
        match self {
            Self::Playlists => "playlists",
            Self::Albums => "albums",
            Self::Artists => "artists",
            Self::Tracks => "tracks",
            Self::Radio => "radios",
            Self::Podcasts => "podcasts",
            Self::Audiobooks => "audiobooks",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Playlists => "Playlists",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::Tracks => "Tracks",
            Self::Radio => "Radio",
            Self::Podcasts => "Podcasts",
            Self::Audiobooks => "Audiobooks",
        }
    }
    fn media_type(self) -> &'static str {
        match self {
            Self::Playlists => "playlist",
            Self::Albums => "album",
            Self::Artists => "artist",
            Self::Tracks => "track",
            Self::Radio => "radio",
            Self::Podcasts => "podcast",
            Self::Audiobooks => "audiobook",
        }
    }
}

impl Order {
    const WITHOUT_YEAR: [Self; 5] = [
        Self::Name,
        Self::RecentlyAdded,
        Self::LastPlayed,
        Self::MostPlayed,
        Self::Random,
    ];
    const WITH_YEAR: [Self; 6] = [
        Self::Name,
        Self::RecentlyAdded,
        Self::LastPlayed,
        Self::MostPlayed,
        Self::Year,
        Self::Random,
    ];

    /// The field and direction a server from schema `SORT_FIELDS_SCHEMA`
    /// takes instead of `order_by`. Random has no direction.
    pub fn sort(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Name => ("sort_name", Some("asc")),
            Self::RecentlyAdded => ("timestamp_added", Some("desc")),
            Self::LastPlayed => ("last_played", Some("desc")),
            Self::MostPlayed => ("play_count", Some("desc")),
            Self::Year => ("year", Some("desc")),
            Self::Random => ("random", None),
        }
    }

    /// Put this order into a library listing's arguments, in the spelling the
    /// server understands: `sort_field` and `sort_direction` from schema
    /// `SORT_FIELDS_SCHEMA` (where `order_by` is deprecated), `order_by` before.
    pub fn apply(self, args: &mut Value, sort_fields: bool) {
        if sort_fields {
            let (field, direction) = self.sort();
            args["sort_field"] = json!(field);
            if let Some(direction) = direction {
                args["sort_direction"] = json!(direction);
            }
        } else {
            args["order_by"] = json!(self.order_by());
        }
    }

    /// The server's spelling stays beside the UI choices that select it.
    pub fn order_by(self) -> &'static str {
        match self {
            Self::Name => "sort_name",
            Self::RecentlyAdded => "timestamp_added_desc",
            Self::LastPlayed => "last_played_desc",
            Self::MostPlayed => "play_count_desc",
            Self::Year => "year_desc",
            Self::Random => "random",
        }
    }

    /// A compact label leaves room for the active filter and page controls.
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::RecentlyAdded => "recently added",
            Self::LastPlayed => "last played",
            Self::MostPlayed => "most played",
            Self::Year => "year",
            Self::Random => "random",
        }
    }

    /// Year is offered for albums only: 2.11 lists no year sort for library
    /// tracks and rejects one (`controllers/music/sorting.py`, 2.11.0b8).
    fn next(self, kind: Kind) -> Self {
        let orders: &[Self] = if kind == Kind::Albums {
            &Self::WITH_YEAR
        } else {
            &Self::WITHOUT_YEAR
        };
        let index = orders.iter().position(|order| *order == self).unwrap_or(0);
        orders[(index + 1) % orders.len()]
    }
}

/// What an item names besides itself and can be opened: the album and the
/// artists of a track, the show of an episode.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub kind: &'static str,
    pub title: String,
    pub uri: String,
    pub target: Target,
}

impl Link {
    fn all(v: &Value) -> Vec<Self> {
        let artists = v["artists"].as_array().into_iter().flatten();
        [("album", &v["album"]), ("podcast", &v["podcast"])]
            .into_iter()
            .chain(artists.map(|artist| ("artist", artist)))
            .filter_map(|(kind, v)| {
                let value = |key: &str| v[key].as_str().filter(|value| !value.is_empty());
                let (id, provider) = (value("item_id")?.into(), value("provider")?.into());
                Some(Self {
                    kind,
                    title: clean(value("name")?),
                    uri: value("uri").unwrap_or_default().into(),
                    target: match kind {
                        "album" => Target::Album { id, provider },
                        "podcast" => Target::Podcast {
                            id,
                            provider,
                            offset: 0,
                        },
                        _ => Target::Artist { id, provider },
                    },
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub title: String,
    pub detail: String,
    /// The artists and album on their own, for a listing with columns.
    pub artist: String,
    pub album: String,
    /// Seconds, or zero when the server does not say.
    pub duration: f64,
    pub uri: String,
    pub kind: String,
    /// Library identity, kept so an item can be named back to the server.
    pub id: String,
    pub provider: String,
    pub favorite: bool,
    /// Whether this row is the server's library copy rather than a provider mapping.
    pub in_library: bool,
    /// The domains of the providers that have it, the preferred one first.
    pub sources: Vec<String>,
    pub playable: bool,
    pub available: bool,
    /// Listening progress, for the media types that report it.
    pub fully_played: bool,
    pub resume_ms: Option<u64>,
    /// Where a playlist's own listing has this item, as the server counts.
    pub position: Option<u64>,
    /// Whether the server lets this user change a playlist's tracks.
    pub editable: bool,
    pub open: Option<Target>,
    pub links: Vec<Link>,
}
impl Media {
    pub fn folder(title: &str, target: Target) -> Self {
        Self {
            title: title.into(),
            detail: "Enter to browse".into(),
            artist: String::new(),
            album: String::new(),
            duration: 0.0,
            uri: String::new(),
            kind: "folder".into(),
            id: String::new(),
            provider: String::new(),
            favorite: false,
            in_library: false,
            sources: Vec::new(),
            playable: false,
            available: true,
            fully_played: false,
            resume_ms: None,
            position: None,
            editable: false,
            open: Some(target),
            links: Vec::new(),
        }
    }
    pub fn parse(v: &Value, hint: &str) -> Self {
        let value = |key: &str| v[key].as_str().unwrap_or_default().to_owned();
        let id = value("item_id");
        let provider = value("provider");
        let in_library = provider == "library";
        let kind = v["media_type"].as_str().unwrap_or(hint).to_owned();
        let uri = value("uri");
        let open = if kind == "folder" {
            v["path"]
                .as_str()
                .filter(|p| !p.is_empty())
                .map(|p| Target::Providers {
                    path: Some(p.into()),
                })
        } else if !id.is_empty() && !provider.is_empty() {
            let (id, provider) = (id.clone(), provider.clone());
            match kind.as_str() {
                "album" => Some(Target::Album { id, provider }),
                "playlist" => Some(Target::Playlist { id, provider }),
                "artist" => Some(Target::Artist { id, provider }),
                "podcast" => Some(Target::Podcast {
                    id,
                    provider,
                    offset: 0,
                }),
                _ => None,
            }
        } else {
            None
        };
        // Both are null when the provider does not report progress, which is
        // not the same as "not played": nothing is shown then.
        let fully_played = v["fully_played"].as_bool().unwrap_or(false);
        let resume_ms = v["resume_position_ms"].as_u64().filter(|ms| *ms > 0);
        let progress = if fully_played {
            " · played".into()
        } else {
            resume_ms.map_or(String::new(), |ms| format!(" · resume {}", position(ms)))
        };
        // What the item belongs to, if the server said: the show for an
        // episode, the artists and album for a track. Falling back to the media
        // type reads better than a provider instance id, which means nothing to
        // anyone reading it.
        let belongs = crate::api::byline(v);
        let belongs = if belongs.is_empty() {
            readable(&kind)
        } else {
            belongs
        };
        // Which episode, and when it came out, matter as much as the show.
        let published = match (episode_number(v), release_date(v)) {
            _ if kind != "podcast_episode" => String::new(),
            (number, date) => [number, date]
                .into_iter()
                .flatten()
                .map(|part| format!(" · {part}"))
                .collect(),
        };
        let detail = clean(&format!("{belongs}{published}{progress}"));
        Self {
            title: clean(&value("name")),
            detail,
            artist: clean(
                &v["artists"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|artist| artist["name"].as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            album: clean(v["album"]["name"].as_str().unwrap_or_default()),
            duration: v["duration"].as_f64().unwrap_or_default(),
            uri: uri.clone(),
            kind: kind.clone(),
            id,
            provider,
            favorite: v["favorite"] == true,
            in_library,
            sources: crate::source::of(v),
            available: v["available"] != false,
            playable: !uri.is_empty()
                && v["is_playable"].as_bool().unwrap_or(matches!(
                    kind.as_str(),
                    "track"
                        | "album"
                        | "artist"
                        | "playlist"
                        | "radio"
                        | "audiobook"
                        | "podcast"
                        | "podcast_episode"
                        | "audio_source"
                )),
            fully_played,
            resume_ms,
            position: v["position"].as_u64(),
            editable: kind == "playlist" && v["is_editable"] == true,
            open,
            links: Link::all(v),
        }
    }

    /// A multi-selection names only playable tracks, never collections or folders.
    fn selectable_track(&self) -> bool {
        self.kind == "track" && self.available && self.playable && !self.uri.is_empty()
    }

    /// The identity Music Assistant needs to name this item back to itself.
    /// These are `ItemMapping`'s only required fields.
    pub fn item(&self) -> Option<Value> {
        (!self.id.is_empty() && !self.provider.is_empty() && !self.kind.is_empty()).then(|| {
            json!({
                "item_id": self.id,
                "provider": self.provider,
                "name": self.title,
                "media_type": self.kind,
            })
        })
    }

    /// Favourites and library saves share the persistable Music Assistant kinds.
    fn library_editable(&self) -> bool {
        !self.uri.is_empty()
            && matches!(
                self.kind.as_str(),
                "track"
                    | "album"
                    | "artist"
                    | "playlist"
                    | "radio"
                    | "audiobook"
                    | "podcast"
                    | "podcast_episode"
            )
    }

    /// Toggle this item's favourite state using the identity MA expects.
    pub fn favorite_action(&self) -> Option<Action> {
        self.library_editable().then(|| Action::Favorite {
            uri: self.uri.clone(),
            media_type: self.kind.clone(),
            library_id: self.in_library.then(|| self.id.clone()),
            favorite: !self.favorite,
        })
    }

    /// Save a provider item before offering library-only edits for it.
    pub fn library_action(&self) -> Option<Action> {
        (!self.in_library && self.library_editable()).then(|| Action::AddToLibrary {
            uri: self.uri.clone(),
        })
    }

    /// Whether this kind of item keeps a listening position worth editing.
    fn tracks_progress(&self) -> bool {
        matches!(self.kind.as_str(), "podcast_episode" | "audiobook")
    }
}

/// A media type as a person would say it: "podcast episode", not
/// "podcast_episode".
fn readable(kind: &str) -> String {
    kind.replace('_', " ")
}

/// A resume point, which for an audiobook is routinely hours in.
fn position(ms: u64) -> String {
    let seconds = ms / 1000;
    match (seconds / 3600, (seconds % 3600) / 60, seconds % 60) {
        (0, minutes, seconds) => format!("{minutes}:{seconds:02}"),
        (hours, minutes, seconds) => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}
/// The publisher's numbering of an episode, `S2 E14`, `E14` or `S2`, from
/// `season` and `episode_number` (2.11.0b4 and later). Both are null for many
/// feeds and absent before 2.11; anything but a positive whole number is
/// ignored.
pub fn episode_number(v: &Value) -> Option<String> {
    let number = |key: &str| v[key].as_u64().filter(|n| *n > 0);
    match (number("season"), number("episode_number")) {
        (Some(season), Some(episode)) => Some(format!("S{season} E{episode}")),
        (None, Some(episode)) => Some(format!("E{episode}")),
        (Some(season), None) => Some(format!("S{season}")),
        (None, None) => None,
    }
}

/// The calendar date an item was released, from `metadata.release_date`.
/// The server sends an ISO 8601 timestamp (the podcast providers set it in
/// UTC); its date is shown as sent, without converting time zones.
pub fn release_date(v: &Value) -> Option<String> {
    let date = v["metadata"]["release_date"].as_str()?.get(..10)?;
    let shaped = date.bytes().enumerate().all(|(index, byte)| match index {
        4 | 7 => byte == b'-',
        _ => byte.is_ascii_digit(),
    });
    shaped.then(|| date.to_owned())
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(512).collect()
}

/// Fictional catalog for offline previews; no server or audio access.
pub fn demo_listing(target: &Target) -> Vec<Media> {
    let kind = match target {
        Target::Home => return Page::default().items,
        Target::Library { kind, .. } => kind.media_type(),
        Target::Artist { .. } | Target::AppearsOn { .. } => "album",
        Target::Providers { .. } => "playlist",
        Target::Podcast { .. } | Target::UnplayedEpisodes => "podcast_episode",
        Target::Album { .. }
        | Target::Playlist { .. }
        | Target::ArtistTracks { .. }
        | Target::InProgress
        | Target::RecentlyAdded
        | Target::RecentlyPlayed => "track",
    };
    if matches!(target, Target::Playlist { .. }) {
        let tracks = ["First", "Second", "Third"].iter().zip(1..);
        return tracks
            .map(|(name, position)| {
                Media::parse(
                    &json!({"name":format!("{name} sample track"),"position":position,
                            "uri":format!("demo://track/{position}"),"media_type":"track",
                            "artists":[{"name":"Fictional artist"}]}),
                    "track",
                )
            })
            .collect();
    }
    // Only a library playlist can be edited.
    let provider = if kind == "playlist" {
        "library"
    } else {
        "demo"
    };
    vec![Media::parse(
        &json!({"name":format!("Sample {kind} — offline preview"),"item_id":"sample","provider":provider,"is_editable":true,"uri":format!("demo://{kind}/sample"),"media_type":kind,"artists":[{"name":"Fictional artist"}],
                "podcast":{"name":"Fictional show"},"season":2,"episode_number":14,"metadata":{"release_date":"2026-11-01T06:00:00+00:00"}}),
        kind,
    )]
}

#[derive(Clone)]
pub struct Page {
    pub target: Target,
    /// The URI of the item this page was opened from, empty for a page that
    /// is not one item.
    pub uri: String,
    /// Whether it is a playlist whose tracks can be changed.
    pub editable: bool,
    pub title: String,
    pub items: Vec<Media>,
    pub cursor: usize,
    /// What the page is narrowed to here. A library listing has its filter in
    /// the target instead, because the server applies it.
    pub filter: String,
    /// URI-keyed selection follows this page into history, not the cursor.
    pub selected: HashSet<String>,
    pub next: Option<Target>,
    /// Opened from the search results, which going back leads to.
    pub from_results: bool,
}
impl Page {
    /// Whether this page lists one album or playlist, in its own order.
    pub fn is_ordered_collection(&self) -> bool {
        !self.uri.is_empty()
            && matches!(self.target, Target::Album { .. } | Target::Playlist { .. })
    }

    /// Play this album or playlist from one of its items to the end.
    fn play_from(&self, media: &Media) -> Option<Action> {
        (self.is_ordered_collection()
            && media.available
            && media.playable
            && !media.uri.is_empty()
            && self.items.contains(media))
        .then(|| Action::PlayFrom {
            collection: self.uri.clone(),
            start: media.uri.clone(),
        })
    }
}
impl Default for Page {
    fn default() -> Self {
        // What you were in the middle of comes before the whole library.
        let mut items = vec![
            Media::folder("Continue listening", Target::InProgress),
            Media::folder("Unplayed podcasts", Target::UnplayedEpisodes),
            Media::folder("Recently added", Target::RecentlyAdded),
            Media::folder("Recently played", Target::RecentlyPlayed),
        ];
        for kind in [
            Kind::Playlists,
            Kind::Albums,
            Kind::Artists,
            Kind::Tracks,
            Kind::Radio,
            Kind::Podcasts,
            Kind::Audiobooks,
        ] {
            items.push(Media::folder(
                kind.label(),
                Target::Library {
                    kind,
                    offset: 0,
                    favorite: false,
                    search: None,
                    order: Order::Name,
                },
            ));
        }
        items.push(Media::folder(
            "Favorite tracks",
            Target::Library {
                kind: Kind::Tracks,
                offset: 0,
                favorite: true,
                search: None,
                order: Order::Name,
            },
        ));
        items.push(Media::folder(
            "Favorite albums",
            Target::Library {
                kind: Kind::Albums,
                offset: 0,
                favorite: true,
                search: None,
                order: Order::Name,
            },
        ));
        items.push(Media::folder(
            "Favorite artists",
            Target::Library {
                kind: Kind::Artists,
                offset: 0,
                favorite: true,
                search: None,
                order: Order::Name,
            },
        ));
        items.push(Media::folder(
            "Favorite playlists",
            Target::Library {
                kind: Kind::Playlists,
                offset: 0,
                favorite: true,
                search: None,
                order: Order::Name,
            },
        ));
        items.push(Media::folder(
            "Favorite radio",
            Target::Library {
                kind: Kind::Radio,
                offset: 0,
                favorite: true,
                search: None,
                order: Order::Name,
            },
        ));
        items.push(Media::folder(
            "Browse music providers",
            Target::Providers { path: None },
        ));
        Self {
            target: Target::Home,
            uri: String::new(),
            editable: false,
            title: "Music library".into(),
            items,
            cursor: 0,
            filter: String::new(),
            next: None,
            from_results: false,
            selected: HashSet::new(),
        }
    }
}

#[derive(Default)]
pub struct Browser {
    pub page: Page,
    pub history: Vec<Page>,
    pub generation: u64,
    pub loading: bool,
    pub error: String,
    /// The input stays here so a browser filter cannot leak into global search.
    pub filtering: bool,
    pub filter_input: String,
    /// Whether a playlist edit was sent and has not been answered. Positions
    /// shown are out of date until then.
    pub editing: bool,
    /// Where a moved track is highlighted once the page has been read again.
    follow: Option<(u64, String)>,
    /// When progress was last re-read, so a playing audiobook's steady stream
    /// of playlog updates cannot turn into a steady stream of requests.
    refreshed: Option<std::time::Instant>,
    /// Entries the library leaves out.
    hidden: Vec<LibraryEntry>,
}
impl Browser {
    fn home_page(&self) -> Page {
        let mut page = Page::default();
        let mut entries = LibraryEntry::ALL.iter();
        page.items
            .retain(|_| entries.next().is_none_or(|e| !self.hidden.contains(e)));
        page
    }

    /// Leave entries out of the library, whose cursor stays on the same one if
    /// that is still there.
    pub fn hide(&mut self, hidden: &[LibraryEntry]) {
        if self.hidden == hidden {
            return;
        }
        self.hidden = hidden.to_vec();
        let items = self.home_page().items;
        // Before anything is opened the library is the page itself.
        let Some(page) = self.library_mut() else {
            return;
        };
        let title = page.items.get(page.cursor).map(|item| &item.title);
        let kept = items.iter().position(|item| Some(&item.title) == title);
        page.cursor = kept.unwrap_or(page.cursor.min(items.len().saturating_sub(1)));
        page.items = items;
    }

    /// Whether what is on screen would show a change in listening progress.
    fn shows_progress(&self) -> bool {
        matches!(
            self.page.target,
            Target::InProgress
                | Target::RecentlyPlayed
                | Target::UnplayedEpisodes
                | Target::Podcast { .. }
                | Target::Library {
                    kind: Kind::Podcasts | Kind::Audiobooks,
                    ..
                }
        )
    }

    /// Re-read the listing when progress changed elsewhere, at most this often.
    pub fn progress_changed(&mut self, now: std::time::Instant) -> Option<Action> {
        const THROTTLE: std::time::Duration = std::time::Duration::from_secs(3);
        if self.loading
            || !self.shows_progress()
            || self
                .refreshed
                .is_some_and(|last| now.saturating_duration_since(last) < THROTTLE)
        {
            return None;
        }
        self.refreshed = Some(now);
        Some(self.reload())
    }
    /// Note an edit that was sent, so no other is based on the old positions.
    pub fn edit_sent(&mut self, action: &Action) {
        if let Action::EditPlaylist { uri, change, .. } = action {
            self.editing = true;
            self.follow = match change {
                crate::playlists::Change::MoveTo(to) => Some((*to, uri.clone())),
                crate::playlists::Change::Remove => None,
            };
        }
    }
    /// An edit was answered. Its page is read again if it is still shown,
    /// after a failure too, because the playlist may then not be as listed.
    pub fn edit_answered(&mut self, playlist_id: &str, done: bool) -> Option<Action> {
        self.editing = false;
        if !done {
            self.follow = None;
        }
        if self.page.editable_playlist() == Some(playlist_id) {
            return Some(self.reload());
        }
        self.follow = None;
        None
    }
    /// Start typing the filter of a library listing.
    pub(crate) fn start_filter(&mut self) {
        if let Target::Library { search, .. } = &self.page.target {
            self.filter_input = search.clone().unwrap_or_default();
            self.filtering = true;
        }
    }
    /// Read a library listing again without its filter.
    pub(crate) fn unfilter(&mut self) -> Action {
        let mut target = self.page.target.clone();
        if let Target::Library { search, offset, .. } = &mut target {
            *search = None;
            *offset = 0;
        }
        self.replace(target)
    }
    /// Open what an item leads to, remembering which item it was.
    pub fn open(&mut self, target: Target, media: &Media) -> Action {
        let action = self.navigate(target, media.title.clone());
        self.page.uri = media.uri.clone();
        self.page.editable = media.editable;
        action
    }
    pub fn follow_link(&mut self, link: Link) -> Action {
        let action = self.navigate(link.target, link.title);
        self.page.uri = link.uri;
        action
    }
    pub fn navigate(&mut self, target: Target, title: String) -> Action {
        if self.history.len() == 32 {
            self.history.remove(0);
        }
        self.history.push(self.page.clone());
        self.page = Page {
            target,
            uri: String::new(),
            editable: false,
            title,
            items: vec![],
            cursor: 0,
            filter: String::new(),
            selected: HashSet::new(),
            next: None,
            from_results: false,
        };
        self.reload()
    }
    /// Replace the visible page when its listing controls change, not its path.
    pub fn replace(&mut self, target: Target) -> Action {
        let title = std::mem::take(&mut self.page.title);
        let uri = std::mem::take(&mut self.page.uri);
        let from_results = self.page.from_results;
        self.page = Page {
            target,
            uri,
            editable: false,
            title,
            items: vec![],
            cursor: 0,
            filter: String::new(),
            selected: HashSet::new(),
            next: None,
            from_results,
        };
        self.reload()
    }
    /// Close what was opened from the search results, and anything opened from
    /// there, so that pages from one result do not pile up under the next.
    pub fn close_results(&mut self) {
        while self.page.from_results || self.history.iter().any(|page| page.from_results) {
            self.back();
        }
    }
    pub fn reload(&mut self) -> Action {
        self.generation += 1;
        self.error.clear();
        if self.page.target == Target::Home {
            self.page = self.home_page();
            self.loading = false;
            return Action::None;
        }
        self.loading = true;
        Action::Browse {
            generation: self.generation,
            target: self.page.target.clone(),
        }
    }
    pub fn back(&mut self) {
        self.generation += 1;
        self.loading = false;
        self.error.clear();
        self.page = self.history.pop().unwrap_or_else(|| self.home_page());
    }
    /// The library page, wherever it is: open, or under what was opened.
    pub fn library_mut(&mut self) -> Option<&mut Page> {
        let page = if self.page.target == Target::Home {
            &mut self.page
        } else {
            self.history.first_mut()?
        };
        (page.target == Target::Home).then_some(page)
    }

    /// Leave every open page for the library, keeping its place.
    pub fn home(&mut self) {
        if self.page.target == Target::Home {
            return;
        }
        self.history.truncate(1);
        self.back();
    }
    pub fn apply(
        &mut self,
        generation: u64,
        result: std::result::Result<(Vec<Media>, Option<Target>), String>,
    ) {
        if generation != self.generation {
            return;
        }
        self.loading = false;
        match result {
            Ok((items, next)) => {
                self.page.selected.retain(|uri| {
                    items
                        .iter()
                        .any(|item| item.selectable_track() && item.uri == *uri)
                });
                self.page.items = items;
                self.page.next = next;
                if let Some((position, uri)) = self.follow.take() {
                    let moved = |item: &Media| item.position == Some(position) && item.uri == uri;
                    if let Some(row) = self.page.items.iter().position(moved) {
                        self.page.cursor = row;
                    }
                }
                self.page.cursor = self
                    .page
                    .cursor
                    .min(self.page.items.len().saturating_sub(1));
            }
            Err(error) => {
                self.error = error;
                self.page.items.clear();
                self.page.next = None;
            }
        }
    }
}

/// Shows asked for their episodes at once. Assembling this list costs one
/// request per subscription, so they overlap — but not without bound, because
/// the server answering them is the one also serving the audio.
const CONCURRENT_SHOWS: usize = 6;
/// Most episodes the unplayed list will gather, so a large subscription list
/// cannot turn into an unbounded read.
const MAX_UNPLAYED: usize = 300;
/// Most pages read from one show for the unplayed shelf, so a long back
/// catalogue of finished episodes costs a bounded number of reads.
const MAX_SHOW_PAGES: usize = 10;

/// The first API schema whose `podcast_episodes` returns one sorted page
/// (2.11.0b6). Older servers ignore `limit` and `offset` and return every
/// episode in the provider's order.
pub const PAGED_EPISODES_SCHEMA: u32 = 99;

/// Episodes newest first by the server's `position`, which counts from the
/// oldest, then by release date. Episodes with neither keep the order they
/// arrived in, which is the server's own.
fn newest_first(episodes: &mut [Value]) {
    episodes.sort_by(|a, b| {
        let key = |v: &Value| {
            (
                v["position"].as_u64(),
                v["metadata"]["release_date"].as_str().map(str::to_owned),
            )
        };
        key(b).cmp(&key(a))
    });
}

impl ApiClient {
    /// One page of a show's episodes, newest first, and the page after it.
    ///
    /// A server that pages is asked for the page. Anything older, or a server
    /// whose schema is not known yet, is asked for everything (`limit: 0`,
    /// which a paging server also honours) and paged here, so a long show is
    /// never cut short at the server's default page size.
    ///
    /// `unplayed` leaves out finished episodes before the page is cut: a paging
    /// server does it itself (`fully_played: false`, which also keeps those
    /// with unknown progress), and an older server's full list is filtered
    /// here, so a show whose newest hundred are all played still has its
    /// older unplayed episodes found.
    async fn podcast_episodes(
        &self,
        id: &str,
        provider: &str,
        offset: usize,
        unplayed: bool,
        // How many to return from a server that sends the whole show; one
        // that pages always returns its own page of `PAGE_SIZE`.
        size: usize,
    ) -> Result<(Vec<Value>, Option<usize>)> {
        let paged = self.schema_at_least(PAGED_EPISODES_SCHEMA);
        let (limit, from) = if paged { (PAGE_SIZE, offset) } else { (0, 0) };
        let mut args = json!({
            "item_id":id,"provider_instance_id_or_domain":provider,
            "sort_field":"position","sort_direction":"desc",
            "limit":limit,"offset":from,
        });
        if paged && unplayed {
            args["fully_played"] = json!(false);
        }
        let listing = self
            .command("music/podcasts/podcast_episodes", args)
            .await?;
        let mut episodes = listing
            .as_array()
            .ok_or_else(|| anyhow!("Invalid podcast episode listing"))?
            .clone();
        newest_first(&mut episodes);
        if paged {
            let next = (episodes.len() == PAGE_SIZE).then_some(offset + PAGE_SIZE);
            return Ok((episodes, next));
        }
        if unplayed {
            episodes.retain(|episode| episode["fully_played"] != true);
        }
        let total = episodes.len();
        let page: Vec<Value> = episodes.into_iter().skip(offset).take(size).collect();
        let next = (offset + size < total).then_some(offset + size);
        Ok((page, next))
    }
}

impl ApiClient {
    /// Every unfinished episode across every show, newest first within each.
    ///
    /// There is no request for this across shows, so the shows are listed and
    /// then each is asked for its episodes: one request per subscription,
    /// which is why it is bounded and overlapped rather than issued in a loop.
    /// From 2.11.0b6 each show filters its own finished episodes
    /// (`fully_played: false`), so its newest unplayed page arrives even when
    /// the newest hundred are all played. On 2.10.x each show's episodes are
    /// filtered here.
    async fn unplayed_episodes(&self) -> Result<(Vec<Media>, Option<Target>)> {
        use futures_util::StreamExt;
        let shows = self
            .command("music/podcasts/library_items", {
                let mut args = json!({"limit":PAGE_SIZE,"offset":0});
                Order::Name.apply(&mut args, self.schema_at_least(SORT_FIELDS_SCHEMA));
                args
            })
            .await?;
        let shows: Vec<(String, String)> = shows
            .as_array()
            .ok_or_else(|| anyhow!("Invalid podcast listing"))?
            .iter()
            .filter_map(|show| {
                let id = show["item_id"].as_str().filter(|id| !id.is_empty())?;
                let provider = show["provider"].as_str().filter(|p| !p.is_empty())?;
                Some((id.to_owned(), provider.to_owned()))
            })
            .collect();

        let listings = futures_util::stream::iter(shows)
            .map(|(id, provider)| async move {
                // Within a show the newest episode is the one to reach for.
                // Pages are followed until the shelf could be filled, so a
                // run of finished episodes does not hide older unplayed ones.
                let mut unplayed = Vec::new();
                let mut offset = Some(0);
                for _ in 0..MAX_SHOW_PAGES {
                    let Some(from) = offset.filter(|_| unplayed.len() < MAX_UNPLAYED) else {
                        break;
                    };
                    // A server sending the whole show is read once.
                    let (episodes, next) = self
                        .podcast_episodes(&id, &provider, from, true, MAX_UNPLAYED)
                        .await?;
                    unplayed.extend(
                        episodes
                            .iter()
                            .map(|episode| Media::parse(episode, "podcast_episode"))
                            .filter(|episode| !episode.fully_played),
                    );
                    offset = next;
                }
                Ok::<_, anyhow::Error>(unplayed)
            })
            .buffered(CONCURRENT_SHOWS)
            .collect::<Vec<_>>()
            .await;

        // The browser has one success/error state, so do not present a partial
        // shelf as a complete list. Check every read before the item limit can
        // hide a failure in a later show. The usual browser retry reloads all.
        if let Some(error) = listings.iter().find_map(|listing| listing.as_ref().err()) {
            let failed = listings.iter().filter(|listing| listing.is_err()).count();
            return Err(anyhow!(
                "Unplayed podcast list incomplete: could not load episodes for {failed} of {} shows ({error})",
                listings.len()
            ));
        }
        let mut items = Vec::new();
        for listing in listings {
            items.extend(listing?);
            if items.len() >= MAX_UNPLAYED {
                items.truncate(MAX_UNPLAYED);
                break;
            }
        }
        Ok((items, None))
    }

    /// The row of an artist that leads to the albums of others. The server
    /// only knows them for a library artist; it is left out when there are
    /// none, or when that cannot be told.
    async fn appears_on(&self, target: &Target) -> Option<Media> {
        let Target::Artist { id, provider } = target else {
            return None;
        };
        if provider != "library" || !self.schema_at_least(APPEARS_ON_SCHEMA) {
            return None;
        }
        let args = json!({"item_id":id,"provider_instance_id_or_domain":provider});
        let count = self
            .command("music/artists/artist_appears_on_count", args)
            .await
            .ok()?
            .as_u64()
            .filter(|count| *count > 0)?;
        let (id, provider) = (id.clone(), provider.clone());
        let mut folder = Media::folder("Appears on", Target::AppearsOn { id, provider });
        folder.detail = format!("{count} album{}", if count == 1 { "" } else { "s" });
        Some(folder)
    }

    pub async fn browse(&self, target: &Target) -> Result<(Vec<Media>, Option<Target>)> {
        let (command, args, hint) = match target {
            Target::Home => return Ok((Page::default().items, None)),
            // Assembled from many reads rather than served by one.
            Target::UnplayedEpisodes => return self.unplayed_episodes().await,
            Target::Library {
                kind,
                offset,
                favorite,
                search,
                order,
            } => {
                let mut args = json!({
                    "limit":PAGE_SIZE,
                    "offset":offset,
                    "favorite":if *favorite {Some(true)} else {None}
                });
                order.apply(&mut args, self.schema_at_least(SORT_FIELDS_SCHEMA));
                if let Some(search) = search {
                    args["search"] = Value::String(search.clone());
                }
                (
                    format!("music/{}/library_items", kind.endpoint()),
                    args,
                    kind.media_type(),
                )
            }
            Target::Album { id, provider } => (
                "music/albums/album_tracks".into(),
                whole(id, provider),
                "track",
            ),
            Target::Playlist { id, provider } => (
                "music/playlists/playlist_tracks".into(),
                whole(id, provider),
                "track",
            ),
            Target::Artist { id, provider } => (
                "music/artists/artist_albums".into(),
                whole(id, provider),
                "album",
            ),
            Target::ArtistTracks { id, provider } => (
                "music/artists/artist_tracks".into(),
                whole(id, provider),
                "track",
            ),
            Target::AppearsOn { id, provider } => (
                "music/artists/artist_appears_on".into(),
                whole(id, provider),
                "album",
            ),
            Target::Podcast {
                id,
                provider,
                offset,
            } => {
                let (episodes, next) = self
                    .podcast_episodes(id, provider, *offset, false, PAGE_SIZE)
                    .await?;
                let items = episodes
                    .iter()
                    .map(|episode| Media::parse(episode, "podcast_episode"))
                    .collect();
                let next = next.map(|offset| Target::Podcast {
                    id: id.clone(),
                    provider: provider.clone(),
                    offset,
                });
                return Ok((items, next));
            }
            // Shelves are server-defined lists, not paged libraries.
            Target::InProgress => (
                "music/in_progress_items".into(),
                json!({ "limit": PAGE_SIZE }),
                "",
            ),
            Target::RecentlyAdded => (
                "music/recently_added_tracks".into(),
                json!({ "limit": PAGE_SIZE }),
                "track",
            ),
            Target::RecentlyPlayed => (
                "music/recently_played_items".into(),
                json!({ "limit": 50 }),
                "",
            ),
            Target::Providers { path } => ("music/browse".into(), json!({"path":path}), ""),
        };
        let (value, appears_on) =
            tokio::join!(self.command(&command, args), self.appears_on(target));
        let value = value?;
        let rows = value
            .as_array()
            .ok_or_else(|| anyhow!("Invalid music listing"))?;
        let mut items: Vec<_> = rows.iter().map(|v| Media::parse(v, hint)).collect();
        // Below the tracks, which go in front of it next.
        if let Some(folder) = appears_on {
            items.insert(0, folder);
        }
        if let Target::Artist { id, provider } = target {
            items.insert(
                0,
                Media::folder(
                    "Top tracks",
                    Target::ArtistTracks {
                        id: id.clone(),
                        provider: provider.clone(),
                    },
                ),
            );
        }
        let next = match target {
            Target::Library {
                kind,
                offset,
                favorite,
                search,
                order,
            } if rows.len() == PAGE_SIZE => Some(Target::Library {
                kind: *kind,
                offset: offset + PAGE_SIZE,
                favorite: *favorite,
                search: search.clone(),
                order: *order,
            }),
            _ => None,
        };
        Ok((items, next))
    }
}

/// The first released API schema with `artist_appears_on`, that of 2.11.0.
const APPEARS_ON_SCHEMA: u32 = 133;

/// The whole of a collection: 2.11 answers with its first 500 items unless
/// told otherwise, and 2.10 always answers with all of them.
fn whole(id: &str, provider: &str) -> Value {
    json!({"item_id":id,"provider_instance_id_or_domain":provider,"limit":0})
}

/// Do what the configuration says with an item that plays rather than opens.
pub fn activate(app: &mut App, media: &Media) -> Action {
    use crate::config::TrackAction;
    if app.track_action == TrackAction::Menu {
        return choose(app, media);
    }
    if !queue_player_available(app) {
        app.status = "Select an available speaker first".into();
        return Action::None;
    }
    if !media.available || !media.playable {
        app.status = "This item is not available for playback".into();
        return Action::None;
    }
    let uri = media.uri.clone();
    match app.track_action {
        TrackAction::PlayNext => Action::PlayNext(uri),
        TrackAction::AddToQueue => Action::Enqueue(uri),
        // Search results say nothing about what should follow them.
        TrackAction::PlayFromHere if app.focus == Focus::Music => {
            let from = app.music.page.play_from(media);
            from.unwrap_or(Action::Play(uri))
        }
        _ => Action::Play(uri),
    }
}

pub fn choose(app: &mut App, media: &Media) -> Action {
    let player = app
        .players
        .iter()
        .find(|p| Some(&p.id) == app.selected_id.as_ref() && p.available && app.connected);
    let mut entries: Vec<crate::controls::Entry> = Vec::new();
    if player.is_some() && media.available && media.playable {
        entries.extend(
            [
                ("Play now (replace queue)", Action::Play(media.uri.clone())),
                ("Play next", Action::PlayNext(media.uri.clone())),
                ("Add to queue", Action::Enqueue(media.uri.clone())),
            ]
            .into_iter()
            .map(|(label, action)| crate::controls::Entry {
                section: "Play this item",
                label: label.into(),
                action,
            }),
        );
        // Only a book: MA 2.10.9 ignores a chapter `start_item` for an episode.
        if media.kind == "audiobook" && !media.uri.is_empty() {
            entries.push(crate::controls::Entry {
                section: "Play this item",
                label: "Chapters…".into(),
                action: Action::LoadChapters {
                    uri: media.uri.clone(),
                },
            });
        }
        if matches!(
            media.kind.as_str(),
            "track" | "album" | "artist" | "playlist"
        ) {
            entries.push(crate::controls::Entry {
                section: "Play this item",
                label: "Start radio".into(),
                action: Action::StartRadio(media.uri.clone()),
            });
        }
        // Only from the album's or playlist's own page: a search result says
        // nothing about what should follow it. Last, so it moves no other entry.
        if let Some(action) = (app.focus == Focus::Music)
            .then(|| app.music.page.play_from(media))
            .flatten()
        {
            entries.push(crate::controls::Entry {
                section: "Play this item",
                label: "Play from here (replace queue)".into(),
                action,
            });
        }
    }
    entries.extend(link_entries(app, media));
    entries.extend(library_entries(media));
    if app.focus == Focus::Music {
        entries.extend(crate::playlists::entries(app, media));
    }
    // Reading about an item needs no speaker. Last, so it moves no other entry.
    entries.extend(about_entries(media));
    open_menu(app, &media.title, entries)
}

/// The menu of the selected queue item. It acts on that place in the queue, so
/// unlike `choose` it offers nothing that would replace the queue by accident.
pub fn choose_queued(app: &mut App) -> Action {
    let Some(item) = app
        .queue
        .get(app.queue_cursor)
        .filter(|item| !item.id.is_empty())
        .cloned()
    else {
        return Action::None;
    };
    let mut entries = Vec::new();
    if queue_player_available(app) {
        let id = &item.id;
        let moved = |shift: i32| json!({"queue_item_id": id, "pos_shift": shift});
        let last = app.queue_cursor + 1 == app.queue.len();
        for (shown, label, name, args) in [
            (true, "Play now", "play_index", json!({"index": id})),
            (app.queue_cursor > 0, "Move up", "move_item", moved(-1)),
            (!last, "Move down", "move_item", moved(1)),
            (
                true,
                "Remove from queue",
                "delete_item",
                json!({"item_id_or_index": id}),
            ),
        ] {
            if shown {
                entries.push(crate::controls::Entry {
                    section: "This queue item",
                    label: label.into(),
                    action: Action::Command(crate::controls::Command::Queue {
                        id: app.queue_id.clone(),
                        name,
                        args,
                    }),
                });
            }
        }
    }
    if let Some(media) = &item.media {
        if media.kind == "track" && media.available && media.playable && !entries.is_empty() {
            entries.push(crate::controls::Entry {
                section: "This queue item",
                label: "Start radio (replace queue)".into(),
                action: Action::StartRadio(media.uri.clone()),
            });
        }
        entries.extend(link_entries(app, media));
        entries.extend(library_entries(media));
        entries.extend(about_entries(media));
    }
    open_menu(app, &item.title, entries)
}

/// The menu of what is playing.
pub fn choose_playing(app: &mut App) -> Action {
    let Some(media) = playing(app) else {
        return Action::None;
    };
    let mut entries = link_entries(app, &media);
    entries.extend(library_entries(&media));
    entries.extend(about_entries(&media));
    if entries.is_empty() {
        return Action::None;
    }
    open_menu(app, &media.title, entries)
}

fn playing(app: &App) -> Option<Media> {
    let item = &app.queue_details["current_item"]["media_item"];
    item.is_object().then(|| Media::parse(item, "track"))
}

/// The same for the controls of the player.
pub(crate) fn playing_links(app: &App) -> Vec<crate::controls::Entry> {
    playing(app).map_or_else(Vec::new, |media| link_entries(app, &media))
}

/// Where an item leads besides itself, without the page that is already open.
fn link_entries(app: &App, media: &Media) -> Vec<crate::controls::Entry> {
    let here = (app.focus == Focus::Music).then_some(&app.music.page.target);
    media
        .links
        .iter()
        .filter(|link| Some(&link.target) != here)
        .map(|link| crate::controls::Entry {
            section: crate::controls::GO_TO,
            label: format!("Go to {}: {}", link.kind, link.title),
            action: Action::Open(link.clone()),
        })
        .collect()
}

/// What can be done with an item in the library.
fn library_entries(media: &Media) -> Vec<crate::controls::Entry> {
    let mut entries = Vec::new();
    // Progress is a library fact, not a playback one, so it needs no speaker.
    if media.tracks_progress() {
        if let Some(item) = media.item() {
            entries.extend(
                [("Mark as played", true), ("Mark as not played", false)]
                    .into_iter()
                    .map(|(label, played)| crate::controls::Entry {
                        section: "Listening progress",
                        label: label.into(),
                        action: Action::MarkPlayed {
                            item: item.clone(),
                            played,
                        },
                    }),
            );
        }
    }
    // Library edits are server state, independent of a selected speaker.
    if let Some(action) = media.favorite_action() {
        let label = if media.favorite {
            "Remove from favourites"
        } else {
            "Add to favourites"
        };
        entries.push(crate::controls::Entry {
            section: "Library",
            label: label.into(),
            action,
        });
    }
    if let Some(action) = media.library_action() {
        entries.push(crate::controls::Entry {
            section: "Library",
            label: "Add to library".into(),
            action,
        });
    }
    if !media.uri.is_empty()
        && matches!(
            media.kind.as_str(),
            "track" | "radio" | "podcast_episode" | "audiobook"
        )
    {
        entries.push(crate::controls::Entry {
            section: "Library",
            label: "Add to playlist…".into(),
            action: Action::LoadPlaylists {
                uri: media.uri.clone(),
            },
        });
    }
    entries
}

/// What there is to read about an item.
fn about_entries(media: &Media) -> Vec<crate::controls::Entry> {
    let mut entries = Vec::new();
    if crate::details::offered(&media.kind) && !media.uri.is_empty() {
        entries.push(crate::controls::Entry {
            section: "About",
            label: "Details".into(),
            action: Action::LoadDetails {
                uri: media.uri.clone(),
                title: media.title.clone(),
            },
        });
    }
    if media.kind == "track" && !media.uri.is_empty() {
        entries.push(crate::controls::Entry {
            section: "About",
            label: "Lyrics".into(),
            action: Action::LoadLyrics {
                uri: media.uri.clone(),
                title: media.title.clone(),
            },
        });
    }
    entries
}

/// Show these entries, aimed at the selected speaker.
fn open_menu(app: &mut App, title: &str, entries: Vec<crate::controls::Entry>) -> Action {
    let player = app
        .players
        .iter()
        .find(|p| Some(&p.id) == app.selected_id.as_ref() && p.available && app.connected);
    if entries.is_empty() {
        app.status = if player.is_none() {
            "Select a speaker in Players first, then choose music".into()
        } else {
            "This item is not available for playback".into()
        };
        return Action::None;
    }
    app.menu = Some(crate::controls::Menu {
        player: player.map(|p| p.id.clone()),
        title: match player {
            Some(player) => format!("{title} · on {}", player.name),
            None => title.to_owned(),
        },
        entries,
        cursor: 0,
        prompt: None,
        error: String::new(),
        filter: String::new(),
        filtering: false,
        item: String::new(),
    });
    Action::None
}

fn queue_player_available(app: &App) -> bool {
    app.connected
        && app
            .players
            .iter()
            .any(|p| p.available && Some(&p.id) == app.selected_id.as_ref())
}

/// Queue choices capture the speaker at menu creation; controls::key checks
/// that same speaker again when the choice is submitted.
pub(crate) fn queue_choices(app: &mut App, title: &str, replace: Action, add: Action) -> Action {
    let Some(player) = app
        .players
        .iter()
        .find(|p| Some(&p.id) == app.selected_id.as_ref() && p.available && app.connected)
    else {
        app.status = "Select an available speaker first".into();
        return Action::None;
    };
    app.menu = Some(crate::controls::Menu {
        player: Some(player.id.clone()),
        title: format!("{title} · on {}", player.name),
        entries: vec![
            crate::controls::Entry {
                section: "Queue",
                label: "Replace queue".into(),
                action: replace,
            },
            crate::controls::Entry {
                section: "Queue",
                label: "Add to queue".into(),
                action: add,
            },
        ],
        cursor: 0,
        prompt: None,
        error: String::new(),
        filter: String::new(),
        filtering: false,
        item: String::new(),
    });
    Action::None
}

pub fn key(app: &mut App, key: KeyEvent) -> Option<Action> {
    use crossterm::event::KeyModifiers;

    if app.music.filtering {
        match key.code {
            KeyCode::Esc => {
                app.music.filtering = false;
                app.music.filter_input.clear();
            }
            KeyCode::Enter => {
                let search = app.music.filter_input.trim().to_owned();
                app.music.filtering = false;
                app.music.filter_input.clear();
                let target = match app.music.page.target.clone() {
                    Target::Library {
                        kind,
                        favorite,
                        order,
                        ..
                    } => Target::Library {
                        kind,
                        offset: 0,
                        favorite,
                        search: (!search.is_empty()).then_some(search),
                        order,
                    },
                    _ => return Some(Action::None),
                };
                return Some(app.music.replace(target));
            }
            KeyCode::Backspace => {
                app.music.filter_input.pop();
            }
            KeyCode::Char(c)
                if !c.is_control()
                    && !key.modifiers.contains(KeyModifiers::CONTROL)
                    && app.music.filter_input.len() + c.len_utf8() <= 128 =>
            {
                app.music.filter_input.push(c);
            }
            _ => {}
        }
        return Some(Action::None);
    }

    match key.code {
        KeyCode::Backspace => {
            app.leave_page();
            Some(Action::None)
        }
        KeyCode::Char('f') if key.modifiers.is_empty() => {
            let action = app
                .music
                .page
                .items
                .get(app.music.page.cursor)
                .and_then(Media::favorite_action);
            Some(action.unwrap_or_else(|| {
                app.status = "This item cannot be a favourite".into();
                Action::None
            }))
        }
        KeyCode::Char('r') => Some(app.music.reload()),
        KeyCode::Char('i') if key.modifiers.is_empty() => {
            let media = app.music.page.items.get(app.music.page.cursor).cloned()?;
            Some(crate::details::open(
                app,
                &media.uri,
                &media.title,
                &media.kind,
            ))
        }
        KeyCode::Char('[') => {
            if app.music.loading {
                return Some(Action::None);
            }
            let previous = match app.music.page.target.clone() {
                Target::Library {
                    kind,
                    offset,
                    favorite,
                    search,
                    order,
                } if offset >= PAGE_SIZE => Target::Library {
                    kind,
                    offset: offset - PAGE_SIZE,
                    favorite,
                    search,
                    order,
                },
                Target::Podcast {
                    id,
                    provider,
                    offset,
                } if offset >= PAGE_SIZE => Target::Podcast {
                    id,
                    provider,
                    offset: offset - PAGE_SIZE,
                },
                Target::Library { .. } | Target::Podcast { .. } => {
                    app.status = "Already on the first page".into();
                    return Some(Action::None);
                }
                _ => return None,
            };
            if app
                .music
                .history
                .last()
                .is_some_and(|page| page.target == previous)
            {
                app.music.back();
                Some(Action::None)
            } else {
                Some(app.music.replace(previous))
            }
        }
        KeyCode::Char(']') => {
            if app.music.loading {
                return Some(Action::None);
            }
            Some(if let Some(target) = app.music.page.next.clone() {
                app.music.navigate(target, app.music.page.title.clone())
            } else {
                Action::None
            })
        }
        KeyCode::Char('o') => {
            let target = match app.music.page.target.clone() {
                Target::Library {
                    kind,
                    favorite,
                    search,
                    order,
                    ..
                } => {
                    let order = order.next(kind);
                    app.status = format!("sort: {}", order.label());
                    Target::Library {
                        kind,
                        offset: 0,
                        favorite,
                        search,
                        order,
                    }
                }
                _ => return None,
            };
            Some(app.music.replace(target))
        }
        KeyCode::Char('x') if key.modifiers.is_empty() => {
            if !app.music.loading {
                if let Some(media) = app.music.page.items.get(app.music.page.cursor) {
                    if media.selectable_track() {
                        let selected = &mut app.music.page.selected;
                        if !selected.remove(&media.uri) {
                            selected.insert(media.uri.clone());
                        }
                    } else {
                        app.status = "Only available tracks can be selected".into();
                    }
                }
            }
            Some(Action::None)
        }
        KeyCode::Char('A') => {
            if app.music.page.selected.is_empty() {
                app.status = "No tracks selected".into();
                return Some(Action::None);
            }
            if app.music.loading {
                return Some(Action::None);
            }
            let mut uris = Vec::with_capacity(app.music.page.selected.len());
            for media in &app.music.page.items {
                if media.selectable_track()
                    && app.music.page.selected.contains(&media.uri)
                    && !uris.contains(&media.uri)
                {
                    uris.push(media.uri.clone());
                }
            }
            if uris.is_empty() {
                app.status = "No tracks selected".into();
                Some(Action::None)
            } else {
                let title = format!("{} selected tracks", uris.len());
                Some(queue_choices(
                    app,
                    &title,
                    Action::PlayMany(uris.clone()),
                    Action::EnqueueMany(uris),
                ))
            }
        }
        KeyCode::Delete | KeyCode::Char('J') | KeyCode::Char('K')
            if matches!(app.music.page.target, Target::Playlist { .. }) =>
        {
            use crate::playlists::Step;
            Some(crate::playlists::key(
                app,
                match key.code {
                    KeyCode::Delete => Step::Remove,
                    KeyCode::Char('J') => Step::Down,
                    _ => Step::Up,
                },
            ))
        }
        KeyCode::Char('H') => {
            if app.music.loading {
                return Some(Action::None);
            }
            if !queue_player_available(app) {
                app.status = "Select an available speaker first".into();
                return Some(Action::None);
            }
            let page = &app.music.page;
            let action = page
                .items
                .get(page.cursor)
                .and_then(|media| page.play_from(media));
            Some(action.unwrap_or_else(|| {
                app.status = if app.music.page.is_ordered_collection() {
                    "This item is not available for playback"
                } else {
                    "Open an album or playlist to play from one of its tracks"
                }
                .into();
                Action::None
            }))
        }
        KeyCode::Enter | KeyCode::Char('P') | KeyCode::Char('a') | KeyCode::Char('N') => {
            if app.music.loading {
                return Some(Action::None);
            }
            let Some(media) = app.music.page.items.get(app.music.page.cursor).cloned() else {
                return Some(Action::None);
            };
            if key.code == KeyCode::Enter {
                if let Some(target) = media.open.clone() {
                    return Some(app.music.open(target, &media));
                }
                return Some(activate(app, &media));
            }
            if key.code == KeyCode::Char('P') {
                return Some(choose(app, &media));
            }
            if !queue_player_available(app) {
                app.status = "Select an available speaker first".into();
                return Some(Action::None);
            }
            if key.code == KeyCode::Char('a') {
                if media.kind == "folder" {
                    if let Some(target) = media.open {
                        return Some(queue_choices(
                            app,
                            &media.title,
                            Action::PlayFolder(target.clone()),
                            Action::EnqueueFolder(target),
                        ));
                    }
                } else if matches!(media.kind.as_str(), "album" | "playlist")
                    && media.available
                    && media.playable
                {
                    return Some(queue_choices(
                        app,
                        &media.title,
                        Action::Play(media.uri.clone()),
                        Action::Enqueue(media.uri),
                    ));
                }
            }
            Some(if media.available && media.playable {
                if key.code == KeyCode::Char('a') {
                    Action::Enqueue(media.uri)
                } else {
                    Action::PlayNext(media.uri)
                }
            } else {
                app.status = "This item is not available for playback".into();
                Action::None
            })
        }
        _ => None,
    }
}

pub fn draw(frame: &mut Frame, app: &App, area: Rect) {
    use crate::mouse::{Pane, Spot};
    app.mouse.add(area, Spot::Pane(Pane::Music));
    let browser = &app.music;
    let palette = app.palette;
    let library = match &browser.page.target {
        Target::Library {
            offset,
            search,
            order,
            ..
        } => {
            let filter = search.as_ref().map_or_else(String::new, |search| {
                format!(" · filter \"{}\"", clean(search))
            });
            format!(
                " · page {}{}{} · sort: {}{}",
                *offset / PAGE_SIZE + 1,
                if *offset >= PAGE_SIZE {
                    " · [ prev"
                } else {
                    ""
                },
                if browser.page.next.is_some() {
                    " · ] next"
                } else {
                    ""
                },
                order.label(),
                filter,
            )
        }
        _ => String::new(),
    };
    let selected = if browser.page.selected.is_empty() {
        String::new()
    } else {
        format!(" · {} selected", browser.page.selected.len())
    };
    let among = app.visible(Focus::Music);
    let filtered = if app.filter(Focus::Music).is_empty() {
        String::new()
    } else {
        format!(" · {} of {}", among.len(), browser.page.items.len())
    };
    let label = format!(
        "MUSIC · {}{}{}{}",
        browser.page.title, selected, library, filtered
    );
    let focused = app.focus == Focus::Music;
    let has_back = !browser.history.is_empty();
    let full_title = if has_back {
        format!("{} · {label}", crate::ui::BACK)
    } else {
        label
    };
    let outer = area;
    let area = crate::panes::framed_pane(frame, outer, palette, &full_title, focused);
    if has_back {
        crate::panes::back(app, outer, Spot::Back);
    }
    if !browser.filtering && !browser.loading && browser.error.is_empty() {
        let searched = matches!(
            &browser.page.target,
            Target::Library {
                search: Some(_),
                ..
            }
        );
        if searched || !browser.page.items.is_empty() {
            crate::panes::filter_label(frame, app, outer, Pane::Music, focused);
        }
    }
    if browser.filtering {
        frame.render_widget(
            Paragraph::new(format!(
                "Filter: {}▏  [Enter apply · Esc cancel]",
                browser.filter_input
            )),
            area,
        );
        return;
    }
    if browser.loading || !browser.error.is_empty() || browser.page.items.is_empty() {
        let message = if browser.loading {
            "Loading music…"
        } else if !browser.error.is_empty() {
            &browser.error
        } else {
            "No items here. Try another category, browse providers, or / search."
        };
        frame.render_widget(Paragraph::new(format!("{message}\n\nEnter opens collections · P chooses playback\nBackspace goes back · r retries")).wrap(ratatui::widgets::Wrap {trim:false}),area);
        return;
    }
    if among.is_empty() {
        frame.render_widget(
            Paragraph::new("Nothing matches the filter. Esc clears it.")
                .style(Style::default().fg(palette.secondary)),
            area,
        );
        return;
    }
    let items = among.iter().map(|&index| {
        let m = &browser.page.items[index];
        let marker = if m.selectable_track() {
            if browser.page.selected.contains(&m.uri) {
                "[x]"
            } else {
                "[ ]"
            }
        } else {
            "   "
        };
        let icon = if m.open.is_some() { "›" } else { "♪" };
        let mut first = vec![Span::raw(format!("{marker} {icon} "))];
        if app.source == crate::config::Source::Code && !m.sources.is_empty() {
            let colour = crate::source::colour(&m.sources).unwrap_or(palette.secondary);
            first.push(Span::styled(
                crate::source::code(&m.sources),
                Style::default().fg(colour),
            ));
            first.push(Span::raw(" "));
        }
        first.push(Span::raw(format!(
            "{}{}{}",
            m.title,
            if m.favorite { " ♥" } else { "" },
            if m.available { "" } else { " [unavailable]" }
        )));
        let second = if app.source == crate::config::Source::Column && !m.sources.is_empty() {
            let label = crate::source::label(&m.sources);
            let colour = crate::source::colour(&m.sources).unwrap_or(palette.secondary);
            if m.detail.is_empty() {
                Line::from(vec![
                    Span::raw("  "),
                    Span::styled(label, Style::default().fg(colour)),
                ])
            } else {
                Line::from(vec![
                    Span::styled(
                        format!("  {} · ", m.detail),
                        Style::default().fg(palette.secondary),
                    ),
                    Span::styled(label, Style::default().fg(colour)),
                ])
            }
        } else {
            Line::styled(
                format!("  {}", m.detail),
                Style::default().fg(palette.secondary),
            )
        };
        ListItem::new(vec![Line::from(first), second])
    });
    let len = among.len();
    let selected = among
        .partition_point(|index| *index < browser.page.cursor)
        .min(len - 1);
    let offset = app.mouse.offset(Pane::Music, len, area.height as usize / 2);
    let mut state = ListState::default()
        .with_offset(offset)
        .with_selected(Some(selected));
    frame.render_stateful_widget(
        List::new(items)
            .highlight_symbol("▸ ")
            .highlight_style(palette.selected().fg(palette.accent)),
        area,
        &mut state,
    );
    app.mouse
        .some_tall(Pane::Music, area, state.offset(), 2, &among);
}
