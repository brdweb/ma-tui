//! Music Assistant 2.10.5 HTTP API (bare JSON results, not WS result envelopes).
//! Source-reviewed against server tag 2.10.5 controllers/webserver/controller.py
//! and controllers/player_queues/controller.py command signatures.
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

#[derive(Debug, Clone, Default)]
pub struct Player {
    pub details: Value,
    pub id: String,
    pub name: String,
    pub state: String,
    pub volume: Option<u8>,
    pub available: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Queue {
    pub details: Value,
    pub id: String,
    pub name: String,
    pub state: String,
    pub current_title: String,
    pub current_artist: String,
    pub elapsed: f64,
    /// When it was at that position.
    pub measured: Option<std::time::Instant>,
    pub duration: f64,
    pub items: Vec<QueueItem>,
}
#[derive(Debug, Clone, Default)]
pub struct QueueItem {
    pub media: Option<crate::music::Media>,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration: f64,
}
#[derive(Debug, Clone, Default)]
pub struct Track {
    pub media: Option<crate::music::Media>,
    pub uri: String,
    pub title: String,
    pub artist: String,
}
#[derive(Debug, Clone)]
pub enum Control {
    Toggle,
    Next,
    Previous,
    Seek(f64),
}
#[derive(Clone)]
pub struct ApiClient {
    http: reqwest::Client,
    endpoint: url::Url,
    token: String,
    /// The server's API schema from `/info`, shared by every clone; 0 until
    /// known. Unknown means 2.10.x behaviour.
    schema: std::sync::Arc<std::sync::atomic::AtomicU32>,
    /// How many seconds the server's clock is ahead of ours, once known.
    ahead: std::sync::Arc<parking_lot::Mutex<Option<f64>>>,
}
impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient").finish_non_exhaustive()
    }
}
impl ApiClient {
    /// Built-in MA login. Use a profile token for Home Assistant/OAuth accounts.
    pub async fn login(server: &str, username: &str, password: &str) -> Result<String> {
        let api = Self::new(server, "login")?;
        api.server_version().await?;
        let mut endpoint = api.endpoint.clone();
        endpoint.set_path(&format!(
            "{}/auth/login",
            endpoint.path().strip_suffix("/api").unwrap_or_default()
        ));
        let response = api
            .http
            .post(endpoint)
            .json(&json!({
                "provider_id":"builtin", "device_name":"MA-TUI",
                "credentials":{"username":username,"password":password}
            }))
            .send()
            .await
            .map_err(|_| anyhow!("Login connection failed"))?;
        if !response.status().is_success() {
            return Err(anyhow!(
                "Login rejected (HTTP {})",
                response.status().as_u16()
            ));
        }
        let value: Value = response
            .json()
            .await
            .map_err(|_| anyhow!("Invalid login response"))?;
        if value["success"] != true {
            return Err(anyhow!("Login rejected"));
        }
        let token = value["token"]
            .as_str()
            .ok_or_else(|| anyhow!("Login did not return a token"))?;
        Self::new(server, token)?;
        Ok(token.to_owned())
    }

    pub async fn verify(&self) -> Result<String> {
        // Identify the base URL before sending credentials to its API endpoint.
        let version = self.server_version().await?;
        self.command("auth/me", json!({})).await?;
        self.players().await?;
        Ok(version)
    }

    /// The API schema the server last reported, if it reported one.
    pub fn schema(&self) -> Option<u32> {
        match self.schema.load(std::sync::atomic::Ordering::Relaxed) {
            0 => None,
            schema => Some(schema),
        }
    }

    /// Whether the server reported at least schema `minimum`. An unknown
    /// schema is treated as the oldest supported server (2.10.x), so this is
    /// false until `/info` has said otherwise.
    pub fn schema_at_least(&self, minimum: u32) -> bool {
        self.schema().is_some_and(|schema| schema >= minimum)
    }

    /// The schema for something that outlives this borrow; 0 until known.
    pub fn schema_handle(&self) -> std::sync::Arc<std::sync::atomic::AtomicU32> {
        self.schema.clone()
    }

    /// Read `/info` again, so `schema` follows a server that was upgraded
    /// while this client was running.
    pub async fn refresh_schema(&self) -> Result<()> {
        self.server_version().await.map(|_| ())
    }

    async fn server_version(&self) -> Result<String> {
        let mut endpoint = self.endpoint.clone();
        endpoint.set_path(&format!(
            "{}/info",
            endpoint.path().strip_suffix("/api").unwrap_or_default()
        ));
        let response = self.http.get(endpoint).send().await.map_err(|_| {
            anyhow!("Cannot reach Music Assistant server information; check the server URL")
        })?;
        if !response.status().is_success() {
            return Err(anyhow!("Server information returned HTTP {}; use the direct Music Assistant base URL, not a Home Assistant dashboard or ingress URL", response.status().as_u16()));
        }
        let value: Value = response
            .json()
            .await
            .map_err(|_| anyhow!("This URL did not return Music Assistant server information; use the direct Music Assistant base URL"))?;
        // Anything but a positive whole number is no schema at all.
        let schema = value["schema_version"]
            .as_u64()
            .and_then(|schema| u32::try_from(schema).ok())
            .unwrap_or(0);
        self.schema
            .store(schema, std::sync::atomic::Ordering::Relaxed);
        let version = text(&value, "server_version");
        if version.is_empty() {
            return Err(anyhow!(
                "This URL did not report a Music Assistant server version; check the base URL"
            ));
        }
        Ok(version
            .chars()
            .filter(|c| !c.is_control())
            .take(60)
            .collect())
    }

    pub fn new(server: &str, token: &str) -> Result<Self> {
        let mut endpoint = url::Url::parse(server).map_err(|_| anyhow!("Invalid server URL"))?;
        // Url normalizes empty userinfo away, so reject its raw authority too.
        let raw_authority = server
            .split_once("://")
            .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or_default());
        if raw_authority.is_none_or(|authority| authority.contains('@'))
            || !matches!(endpoint.scheme(), "http" | "https")
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            return Err(anyhow!(
                "Server URL must be HTTP(S), without credentials, query or fragment"
            ));
        }
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(anyhow!("Invalid access token"));
        }
        endpoint.set_path(&format!("{}/api", endpoint.path().trim_end_matches('/')));
        Ok(Self {
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(std::time::Duration::from_secs(3))
                .build()
                .map_err(|_| anyhow!("Unable to initialize HTTP client"))?,
            endpoint,
            token: token.into(),
            schema: Default::default(),
            ahead: Default::default(),
        })
    }
    pub(crate) async fn command(&self, command: &str, args: Value) -> Result<Value> {
        self.command_within(command, args, std::time::Duration::from_secs(10))
            .await
    }
    async fn command_within(
        &self,
        command: &str,
        args: Value,
        limit: std::time::Duration,
    ) -> Result<Value> {
        let response = self
            .http
            .post(self.endpoint.clone())
            .timeout(limit)
            .bearer_auth(&self.token)
            .json(&json!({"message_id":"ma-tui", "command":command,"args":args}))
            .send()
            .await
            .map_err(|_| anyhow!("Music Assistant connection failed"))?;
        let ours = crate::clock::unix_now();
        *self.ahead.lock() = response
            .headers()
            .get(reqwest::header::DATE)
            .and_then(|date| crate::clock::server_now(ours, date.to_str().ok()?))
            .map(|theirs| theirs - ours);
        if !response.status().is_success() {
            if response.status() == reqwest::StatusCode::METHOD_NOT_ALLOWED {
                return Err(anyhow!("Music Assistant API rejected POST /api (HTTP 405); check the server base URL and reverse-proxy routing"));
            }
            return Err(anyhow!(
                "Music Assistant HTTP {}",
                response.status().as_u16()
            ));
        }
        response
            .json()
            .await
            .map_err(|_| anyhow!("Invalid Music Assistant response"))
    }
    async fn active_queue(&self, player_id: &str) -> Result<Value> {
        let v = self
            .command(
                "player_queues/get_active_queue",
                json!({"player_id":player_id}),
            )
            .await?;
        if text(&v, "queue_id").is_empty() {
            return Err(anyhow!("Player has no active queue"));
        }
        Ok(v)
    }
    pub async fn playback_command(
        &self,
        player_id: &str,
        command: crate::controls::Command,
    ) -> Result<()> {
        use crate::controls::Command;
        match command {
            Command::Player { name, mut args } => {
                let path = match name {
                    "sleep_timer/set" | "sleep_timer/clear" => format!("players/{name}"),
                    "set_members" => {
                        args["target_player"] = json!(player_id);
                        self.command("players/cmd/set_members", args).await?;
                        return Ok(());
                    }
                    _ => format!("players/cmd/{name}"),
                };
                args["player_id"] = json!(player_id);
                self.command(&path, args).await?;
            }
            Command::Queue { id, name, mut args } => {
                self.check_queue(player_id, &id).await?;
                args["queue_id"] = json!(id);
                self.command(&format!("player_queues/{name}"), args).await?;
            }
            Command::Transfer { source, target } => {
                self.check_queue(player_id, &source).await?;
                let destination = self.active_queue(&target).await?;
                let target_id = text(&destination, "queue_id");
                if source == target_id {
                    return Err(anyhow!("Players already share this queue"));
                }
                self.command(
                    "player_queues/transfer",
                    json!({"source_queue_id":source,"target_queue_id":target_id}),
                )
                .await?;
            }
        }
        Ok(())
    }
    async fn check_queue(&self, player_id: &str, expected: &str) -> Result<()> {
        let active = self.active_queue(player_id).await?;
        if expected.is_empty() || text(&active, "queue_id") != expected {
            return Err(anyhow!("Active queue changed; refresh before editing it"));
        }
        Ok(())
    }
    pub async fn queue(&self, player_id: &str) -> Result<Queue> {
        let v = self.active_queue(player_id).await?;
        // Reading the items takes time as well, which must not count.
        let now = std::time::Instant::now();
        let ahead = *self.ahead.lock();
        let measured = ahead.and_then(|ahead| {
            now.checked_sub(crate::clock::age(&v, crate::clock::unix_now() + ahead))
        });
        let id = text(&v, "queue_id");
        let mut items = Vec::new();
        loop {
            let rows = self
                .command(
                    "player_queues/items",
                    json!({"queue_id":id,"limit":500,"offset":items.len()}),
                )
                .await?;
            let rows = rows
                .as_array()
                .ok_or_else(|| anyhow!("Invalid queue items"))?;
            items.extend(rows.iter().map(queue_item));
            if rows.len() < 500
                || v["items"]
                    .as_u64()
                    .is_some_and(|total| items.len() as u64 >= total)
            {
                break;
            }
        }
        let current = queue_item(&v["current_item"]);
        Ok(Queue {
            details: v.clone(),
            id,
            name: text(&v, "display_name"),
            state: text(&v, "state"),
            current_title: current.title,
            current_artist: current.artist,
            elapsed: v["elapsed_time"].as_f64().unwrap_or_default(),
            measured: Some(measured.unwrap_or(now)),
            duration: current.duration,
            items,
        })
    }
    pub async fn control(&self, player_id: &str, action: Control) -> Result<()> {
        // Volume is a player command (`players/cmd/volume_*`), not a queue
        // control; it goes through `playback_command`.
        if let Control::Seek(v) = action {
            if !v.is_finite() || v < 0.0 || v >= u64::MAX as f64 {
                return Err(anyhow!("Seek position must be finite and nonnegative"));
            }
        }
        let q = self.active_queue(player_id).await?;
        let id = text(&q, "queue_id");
        let (command, args) = match action {
            Control::Toggle => ("player_queues/play_pause", json!({"queue_id":id})),
            Control::Next => ("player_queues/next", json!({"queue_id":id})),
            Control::Previous => ("player_queues/previous", json!({"queue_id":id})),
            Control::Seek(position) => (
                "player_queues/seek",
                json!({"queue_id":id,"position":position as u64}),
            ),
        };
        self.command(command, args).await?;
        Ok(())
    }
    /// Replace the active queue and start playback immediately.
    pub async fn play_uri(&self, player_id: &str, uri: &str) -> Result<()> {
        self.media(player_id, uri, "replace").await
    }
    /// Append to the active queue without replacing its contents.
    pub async fn enqueue_uri(&self, player_id: &str, uri: &str) -> Result<()> {
        self.media(player_id, uri, "add").await
    }
    /// Replace the active queue with the first URI, then append the rest in order.
    pub async fn play_uris(&self, player_id: &str, uris: &[String]) -> Result<()> {
        if uris.is_empty() {
            return Err(anyhow!("No tracks to play"));
        }
        self.media_uris(player_id, uris, "replace").await
    }
    /// Append each URI in order to the player's active queue, stopping on the
    /// first failed append. Resolve the queue only once for the whole batch.
    pub async fn enqueue_uris(&self, player_id: &str, uris: &[String]) -> Result<()> {
        self.media_uris(player_id, uris, "add").await
    }
    async fn media_uris(&self, player_id: &str, uris: &[String], first_option: &str) -> Result<()> {
        let queue = self.active_queue(player_id).await?;
        let queue_id = queue["queue_id"].as_str().unwrap_or_default();
        for (index, uri) in uris.iter().enumerate() {
            self.command(
                "player_queues/play_media",
                json!({"queue_id":queue_id,"media":uri,"option":if index == 0 { first_option } else { "add" }}),
            )
            .await?;
        }
        Ok(())
    }
    /// Replace the queue with an audiobook and start at one of its chapters.
    /// The server matches `start_item` against each chapter's `position`
    /// (`get_audiobook_resume_point`, server 2.10.9), as a string.
    pub async fn play_chapter(&self, player_id: &str, uri: &str, chapter: u64) -> Result<()> {
        self.play_from(player_id, uri, &chapter.to_string()).await
    }

    /// Replace the queue with a collection and start at one of its items. For
    /// an album or playlist the server matches `start_item` against each item's
    /// URI, starts at the first match and leaves out what comes before it.
    pub async fn play_from(&self, player_id: &str, uri: &str, start_item: &str) -> Result<()> {
        let q = self.active_queue(player_id).await?;
        self.command(
            "player_queues/play_media",
            json!({
                "queue_id":text(&q,"queue_id"),
                "media":uri,
                "option":"replace",
                "start_item":start_item,
            }),
        )
        .await?;
        Ok(())
    }

    pub async fn play_next_uri(&self, player_id: &str, uri: &str) -> Result<()> {
        self.media(player_id, uri, "next").await
    }
    async fn media(&self, player_id: &str, uri: &str, option: &str) -> Result<()> {
        let q = self.active_queue(player_id).await?;
        self.command(
            "player_queues/play_media",
            json!({"queue_id":text(&q,"queue_id"),"media":uri,"option":option}),
        )
        .await?;
        Ok(())
    }

    /// Start a dynamic radio playlist seeded from this item.
    pub async fn start_radio(&self, player_id: &str, uri: &str) -> Result<()> {
        let queue = self.active_queue(player_id).await?;
        // MA uses a dynamic radio playlist URI rather than deprecated radio_mode.
        let radio_uri = if uri.starts_with("radio_playlist://") {
            std::borrow::Cow::Borrowed(uri)
        } else {
            std::borrow::Cow::Owned(format!("radio_playlist://playlist/{uri}"))
        };
        self.command(
            "player_queues/play_media",
            json!({
                "queue_id":text(&queue,"queue_id"),
                "media":radio_uri.as_ref(),
                "option":"replace",
            }),
        )
        .await?;
        Ok(())
    }

    /// Mark a library item played or unplayed. MA names the item itself rather
    /// than a URI, so the caller supplies its identity; the four required
    /// `ItemMapping` fields are enough for the server to resolve it.
    pub async fn mark_played(&self, item: Value, played: bool) -> Result<()> {
        let (command, args) = if played {
            (
                "music/mark_played",
                json!({"media_item":item,"fully_played":true}),
            )
        } else {
            ("music/mark_unplayed", json!({ "media_item": item }))
        };
        self.command(command, args).await?;
        Ok(())
    }

    /// Set favourite state, resolving provider rows back to their library row.
    pub async fn set_favorite(
        &self,
        uri: &str,
        media_type: &str,
        library_id: Option<&str>,
        favorite: bool,
    ) -> Result<()> {
        if favorite {
            self.command("music/favorites/add_item", json!({"item":uri}))
                .await?;
            return Ok(());
        }
        let library_id = match library_id.filter(|id| !id.is_empty()) {
            Some(id) => std::borrow::Cow::Borrowed(id),
            None => std::borrow::Cow::Owned(self.library_item_id(uri).await?),
        };
        self.command(
            "music/favorites/remove_item",
            json!({"media_type":media_type,"library_item_id":library_id.as_ref()}),
        )
        .await?;
        Ok(())
    }

    /// The full item behind a URI. Listings and queue items can be slim
    /// summaries; this is the one that carries everything, chapters included.
    pub async fn item(&self, uri: &str) -> Result<Value> {
        if uri.is_empty() {
            return Err(anyhow!("No item to look up"));
        }
        self.command("music/item_by_uri", json!({ "uri": uri }))
            .await
    }

    /// The bookmarks of one copy of an audiobook or episode.
    pub async fn bookmarks(
        &self,
        copy: &crate::bookmarks::Copy,
    ) -> Result<Vec<crate::bookmarks::Bookmark>> {
        let answer = self
            .command(
                "music/bookmarks",
                json!({
                    "media_type": copy.media_type,
                    "item_id": copy.item_id,
                    "provider_instance_id_or_domain": copy.provider,
                }),
            )
            .await?;
        Ok(crate::bookmarks::parse(&answer, copy))
    }

    /// Add a bookmark, or rename the one at exactly this position.
    pub async fn set_bookmark(
        &self,
        copy: &crate::bookmarks::Copy,
        start: f64,
        name: &str,
    ) -> Result<()> {
        self.command(
            "music/set_bookmark",
            json!({
                "media_type": copy.media_type,
                "provider_instance_id": copy.provider,
                "provider_item_id": copy.item_id,
                "start": start,
                "name": name,
            }),
        )
        .await?;
        Ok(())
    }

    pub async fn remove_bookmark(&self, copy: &crate::bookmarks::Copy, start: f64) -> Result<()> {
        self.command(
            "music/remove_bookmark",
            json!({
                "media_type": copy.media_type,
                "provider_instance_id": copy.provider,
                "provider_item_id": copy.item_id,
                "start": start,
            }),
        )
        .await?;
        Ok(())
    }

    /// A track's lyrics in the shape of a transcript, `[text, cues]`.
    ///
    /// The server looks them up from the whole track, not from its URI, and
    /// may ask lyrics providers one after another before it answers.
    pub async fn lyrics(&self, uri: &str) -> Result<Value> {
        let track = self.item(uri).await?;
        let answer = self.track_lyrics(&track).await?;
        if !crate::lyrics::is_empty(&answer) {
            return Ok(answer);
        }
        // For a library track the server only says what it stored when it last
        // refreshed it, which it does every 90 days. It does look for those of
        // a provider's track.
        match crate::lyrics::provider_copy(&track) {
            Some(copy) => self.track_lyrics(&copy).await,
            None => Ok(answer),
        }
    }

    async fn track_lyrics(&self, track: &Value) -> Result<Value> {
        // The server asks LRCLIB once in 30 seconds, and has others wait.
        self.command_within(
            "metadata/get_track_lyrics",
            json!({ "track": track }),
            std::time::Duration::from_secs(90),
        )
        .await
        .map(|answer| crate::lyrics::as_transcript(&answer))
    }

    // `music/item_by_uri` calls `get_item` (music.py:1088-1099), whose
    // resolver prefers a library row when one exists (base.py:597-616).
    async fn library_item_id(&self, uri: &str) -> Result<String> {
        let item = self.item(uri).await?;
        if item["provider"].as_str() != Some("library") {
            return Err(anyhow!("This item is not in your library"));
        }
        item["item_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("This item is not in your library"))
    }

    /// Save an item so later library-only operations can address it.
    pub async fn add_to_library(&self, uri: &str) -> Result<()> {
        self.command("music/library/add_item", json!({"item":uri}))
            .await?;
        Ok(())
    }

    /// Load one bounded page; 500 editable playlists is enough for this picker.
    pub async fn editable_playlists(&self) -> Result<Vec<crate::music::Media>> {
        let playlists = self
            .command("music/playlists/library_items", {
                let mut args = json!({"limit":500,"offset":0});
                crate::music::Order::Name.apply(
                    &mut args,
                    self.schema_at_least(crate::music::SORT_FIELDS_SCHEMA),
                );
                args
            })
            .await?;
        let playlists = playlists
            .as_array()
            .ok_or_else(|| anyhow!("Invalid playlist listing"))?;
        Ok(playlists
            .iter()
            .filter(|playlist| playlist["is_editable"].as_bool() == Some(true))
            .map(|playlist| crate::music::Media::parse(playlist, "playlist"))
            .collect())
    }

    /// Queue the server-side background task that appends this item.
    pub async fn add_to_playlist(&self, playlist_id: &str, uri: &str) -> Result<()> {
        self.command(
            "music/playlists/add_playlist_tracks",
            json!({"db_playlist_id":playlist_id,"uris":[uri]}),
        )
        .await?;
        Ok(())
    }

    /// Create a playlist and optionally seed its server-side add task.
    pub async fn create_playlist(&self, name: &str, uri: Option<&str>) -> Result<()> {
        let trimmed = name.trim();
        let cleaned = if trimmed.chars().any(|character| character.is_control()) {
            std::borrow::Cow::Owned(
                trimmed
                    .chars()
                    .filter(|character| !character.is_control())
                    .collect::<String>(),
            )
        } else {
            std::borrow::Cow::Borrowed(trimmed)
        };
        let name = cleaned.trim();
        if name.is_empty() || name.chars().count() > 200 {
            return Err(anyhow!("Playlist name must be 1–200 characters"));
        }
        let playlist = self
            .command("music/playlists/create_playlist", json!({"name":name}))
            .await?;
        let playlist_id = playlist["item_id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| anyhow!("Playlist creation did not return an id"))?;
        if let Some(uri) = uri {
            self.add_to_playlist(playlist_id, uri).await?;
        }
        Ok(())
    }

    /// Fetch a cover from the image proxy. It is served without credentials and
    /// resized server-side, so this is a plain GET for a small image.
    pub async fn artwork(&self, proxy_id: &str, pixels: u16) -> Result<crate::artwork::Art> {
        self.artwork_source(
            &crate::artwork::Source::ProxyId(proxy_id.to_owned()),
            pixels,
        )
        .await
    }

    /// Fetch a cover for any [`crate::artwork::Source`] from `/imageproxy`.
    pub async fn artwork_source(
        &self,
        source: &crate::artwork::Source,
        pixels: u16,
    ) -> Result<crate::artwork::Art> {
        let base = self
            .endpoint
            .as_str()
            .strip_suffix("/api")
            .unwrap_or_default();
        let url = crate::artwork::source_url(base, source, pixels)?;
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|_| anyhow!("Album art request failed"))?;
        if !response.status().is_success() {
            return Err(anyhow!("Album art unavailable"));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|_| anyhow!("Album art download failed"))?;
        // A cover is small; anything large enough to be a problem is not one.
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(anyhow!("Album art is too large"));
        }
        crate::artwork::Art::decode(&bytes)
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Track>> {
        let v = self
            .command(
                "music/search",
                json!({"search_query":query,"media_types":["track","album","artist","playlist","radio","audiobook","podcast"],"limit":50}),
            )
            .await?;
        if !v["tracks"].is_array() {
            return Err(anyhow!("Invalid search results"));
        }
        let mut results = Vec::new();
        for (field, label) in [
            ("tracks", ""),
            ("albums", "Album"),
            ("artists", "Artist"),
            ("playlists", "Playlist"),
            ("radio", "Radio"),
            ("audiobooks", "Audiobook"),
            ("podcasts", "Podcast"),
        ] {
            for item in v[field].as_array().into_iter().flatten().take(50) {
                results.push(Track {
                    media: Some(crate::music::Media::parse(
                        item,
                        if label.is_empty() {
                            "track"
                        } else {
                            field.trim_end_matches('s')
                        },
                    )),
                    uri: text(item, "uri"),
                    title: if label.is_empty() {
                        text(item, "name")
                    } else {
                        format!("[{label}] {}", text(item, "name"))
                    },
                    artist: byline(item),
                });
            }
        }
        Ok(results)
    }

    pub async fn players(&self) -> Result<Vec<Player>> {
        let value = self.command("players/all", json!({})).await?;
        let rows = value
            .as_array()
            .ok_or_else(|| anyhow!("Invalid player list"))?;
        Ok(rows
            .iter()
            .map(|v| Player {
                details: v.clone(),
                id: text(v, "player_id"),
                name: text(v, "name"),
                state: text(v, "playback_state"),
                volume: v["volume_level"]
                    .as_u64()
                    .and_then(|n| u8::try_from(n).ok()),
                available: v["available"].as_bool().unwrap_or(false),
            })
            .collect())
    }
}
fn artist(v: &Value) -> String {
    names(&v["artists"])
}

/// Names from a list whose entries may be objects or, for an audiobook's
/// authors and narrators, plain strings.
fn names(list: &Value) -> String {
    list.as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|entry| match entry.as_str() {
                    Some(name) => name.to_owned(),
                    None => text(entry, "name"),
                })
                .filter(|name| !name.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

/// What an item belongs to, which is a different question per media type: the
/// artists and album for a track, the show for a podcast episode, the authors
/// for an audiobook. A track with neither is left blank rather than padded with
/// its own media type.
pub(crate) fn byline(v: &Value) -> String {
    let parts = match v["media_type"].as_str().unwrap_or_default() {
        "podcast_episode" => vec![text(&v["podcast"], "name")],
        "audiobook" => vec![names(&v["authors"]), names(&v["narrators"])],
        _ => vec![artist(v), text(&v["album"], "name")],
    };
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}
fn queue_item(v: &Value) -> QueueItem {
    let title = text(&v["media_item"], "name");
    QueueItem {
        media: v["media_item"]
            .is_object()
            .then(|| crate::music::Media::parse(&v["media_item"], "track")),
        id: text(v, "queue_item_id"),
        title: if title.is_empty() {
            text(v, "name")
        } else {
            title
        },
        artist: byline(&v["media_item"]),
        duration: v["duration"].as_f64().unwrap_or_default(),
    }
}
fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().into()
}
