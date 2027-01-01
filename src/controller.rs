use crate::api::{ApiClient, Control, Player, Queue, Track};
use crate::events::Event;
use crate::ui::Action;
use std::time::Duration;
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
};

pub enum Update {
    Players(Vec<Player>),
    Queue(String, Result<Queue, String>),
    /// Playback position for a queue, straight from the event stream.
    Elapsed(String, f64),
    /// Whether the server is currently telling us about changes itself.
    Stream(bool),
    /// Listening progress changed somewhere in the library.
    Playlog,
    /// A library item changed on the server. `item` is None when it was deleted.
    MediaItem {
        uri: String,
        item: Option<serde_json::Value>,
    },
    /// The cover for what is playing, or none when there is not one.
    Artwork(Option<crate::artwork::Art>),
    /// The chapters of the item at `uri`, which may have stopped playing by
    /// the time this arrives.
    Chapters {
        uri: String,
        chapters: Vec<crate::chapters::Chapter>,
    },
    Offline(String),
    Search(String, Result<Vec<Track>, String>),
    Browse(
        u64,
        Result<(Vec<crate::music::Media>, Option<crate::music::Target>), String>,
    ),
    /// Editable playlists for the picker, answering LoadPlaylists for `uri`.
    Playlists {
        uri: String,
        result: Result<Vec<crate::music::Media>, String>,
    },
    /// An audiobook's chapters for the picker, answering LoadChapters for `uri`.
    ChapterList {
        uri: String,
        result: Result<Vec<crate::chapters::Chapter>, String>,
    },
    /// A playlist edit is done, or was refused.
    PlaylistEdited {
        playlist_id: String,
        change: crate::playlists::Change,
        result: Result<(), String>,
    },
    /// The API schema the server reports, for what the interface may offer.
    Schema(u32),
    /// The playing item's bookmarks, answering LoadBookmarks for `uri`.
    Bookmarks {
        uri: String,
        copy: crate::bookmarks::Copy,
        result: Result<Vec<crate::bookmarks::Bookmark>, String>,
    },
    /// The full item for the details pane, answering LoadDetails for `uri`.
    Details {
        uri: String,
        result: Result<serde_json::Value, String>,
    },
    /// An episode's transcript or a track's lyrics, answering LoadTranscript or
    /// LoadLyrics for `uri`.
    Transcript {
        uri: String,
        result: Result<serde_json::Value, String>,
    },
    Notice(String),
}

pub struct Request {
    pub player: Option<String>,
    pub action: Action,
    pub issued: std::time::Instant,
}
impl Request {
    pub fn new(player: Option<String>, action: Action) -> Self {
        Self {
            player,
            action,
            issued: std::time::Instant::now(),
        }
    }
}

pub struct Controller {
    pub requests: mpsc::Sender<Request>,
    pub selection: watch::Sender<Option<String>>,
    pub updates: mpsc::Receiver<Update>,
    task: JoinHandle<()>,
}

/// One in-flight read, cancelled when a newer one supersedes it or the
/// controller stops, so an abandoned request does not hold a connection open.
#[derive(Default)]
struct Pending(Option<JoinHandle<()>>);

impl Pending {
    fn replace(&mut self, task: JoinHandle<()>) {
        if let Some(previous) = self.0.replace(task) {
            previous.abort();
        }
    }
    fn cancel(&mut self) {
        if let Some(previous) = self.0.take() {
            previous.abort();
        }
    }
    fn finished(&self) -> bool {
        self.0.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

/// A favourite change applied to the rows showing the item under any of its
/// provider URIs. The 2.11 event names only the library item, so its mappings
/// are read; `None` when that read fails or the item has none.
pub async fn favorite_with_mappings(api: &ApiClient, uri: &str, favorite: bool) -> Option<Update> {
    let item = api.item(uri).await.ok()?;
    let mappings = item["provider_mappings"]
        .as_array()
        .filter(|mappings| !mappings.is_empty())?
        .clone();
    Some(Update::MediaItem {
        uri: uri.to_owned(),
        item: Some(serde_json::json!({ "favorite": favorite, "provider_mappings": mappings })),
    })
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }
}

/// How often to re-ask when the server is not telling us about changes, and
/// how often when it is. The live interval only catches a missed event or a
/// socket that died without saying so.
const POLL: Duration = Duration::from_secs(2);
const POLL_LIVE: Duration = Duration::from_secs(30);

/// Which reads the next pass owes. An event names what went stale rather than
/// forcing the whole snapshot to be re-read.
#[derive(Default, Clone, Copy)]
struct Stale {
    players: bool,
    queue: bool,
}

impl Stale {
    fn all() -> Self {
        Self {
            players: true,
            queue: true,
        }
    }
    fn any(self) -> bool {
        self.players || self.queue
    }
}

/// The event stream's next message, or never when there is no stream.
async fn next_event(events: &mut Option<mpsc::Receiver<Event>>) -> Option<Event> {
    match events {
        Some(rx) => rx.recv().await,
        None => std::future::pending().await,
    }
}

impl Controller {
    /// `artwork` is the cover size to fetch in pixels, or `None` for no covers.
    pub fn start(
        api: ApiClient,
        events: Option<mpsc::Receiver<Event>>,
        artwork: Option<u16>,
    ) -> Self {
        let (selection, mut selected) = watch::channel::<Option<String>>(None);
        let (requests, mut commands) = mpsc::channel::<Request>(32);
        let (tx, updates) = mpsc::channel(16);
        let task = tokio::spawn(async move {
            // Re-read on reconnect: the server may have been upgraded.
            let mut learning = Pending::default();
            let mut events = events;
            let mut schema = None;
            // Having a receiver does not mean the socket connected or
            // authenticated. Poll until the stream explicitly reports Online.
            let mut interval = tokio::time::interval(POLL);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            // The queue the last read was about, so an event for some other
            // player's queue costs nothing.
            let mut current: Option<String> = None;
            // Reading the library must never delay a transport key, so browse,
            // search and playlist-picker reads run beside this loop. Only the
            // newest of each matters: superseded requests are cancelled rather
            // than left to finish unread.
            let (mut browsing, mut searching, mut playlists) =
                (Pending::default(), Pending::default(), Pending::default());
            // Waiting for a playlist to change must not delay a transport key
            // either. The interface sends one edit at a time.
            let mut editing = Pending::default();
            // The cover only changes when the item does, so it is fetched then
            // rather than on every queue read.
            let (mut covering, mut cover): (Pending, Option<crate::artwork::Source>) =
                (Pending::default(), None);
            // Chapters likewise belong to the item, not to the snapshot.
            let (mut chaptering, mut chaptered) = (Pending::default(), String::new());
            // One mapping lookup per item; a newer change for it replaces the older.
            let mut favoriting: std::collections::HashMap<String, Pending> = Default::default();
            loop {
                let mut stale = Stale::all();
                tokio::select! {
                    _ = interval.tick() => {},
                    changed = selected.changed() => { if changed.is_err() { break; } },
                    event = next_event(&mut events) => {
                        let Some(event) = event else {
                            // The stream gave up for good; carry on by asking.
                            events = None;
                            interval = tokio::time::interval(POLL);
                            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                            let _ = tx.send(Update::Stream(false)).await;
                            continue;
                        };
                        stale = Stale::default();
                        // Take everything already waiting too, so a burst of
                        // events costs one read rather than one read each.
                        let mut next = Some(event);
                        while let Some(event) = next.take() {
                            match event {
                                Event::Players => stale.players = true,
                                Event::Queue(id) | Event::QueueItems(id) => {
                                    if current.as_deref() == Some(id.as_str()) { stale.queue = true; }
                                }
                                // The only payload read: no request needed, as a rule.
                                Event::Elapsed(id, seconds) => {
                                    if current.as_deref() == Some(id.as_str()) {
                                        // Another track may have begun, which
                                        // the server can say much later.
                                        stale.queue |= seconds < crate::ui::STARTING;
                                        if tx.send(Update::Elapsed(id, seconds)).await.is_err() { return; }
                                    }
                                }
                                // Anything shown may have changed while it was down.
                                Event::Online => {
                                    stale = Stale::all();
                                    // A reconnect can follow a server upgrade.
                                    let (schema, told) = (api.clone(), tx.clone());
                                    learning.replace(tokio::spawn(async move {
                                        let _ = schema.refresh_schema().await;
                                        if let Some(schema) = schema.schema() {
                                            let _ = told.send(Update::Schema(schema)).await;
                                        }
                                    }));
                                    interval = tokio::time::interval(POLL_LIVE);
                                    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                                    if tx.send(Update::Stream(true)).await.is_err() { return; }
                                }
                                Event::Offline => {
                                    interval = tokio::time::interval(POLL);
                                    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                                    if tx.send(Update::Stream(false)).await.is_err() { return; }
                                }
                                // Progress changed somewhere — possibly in
                                // Audiobookshelf or the web interface. The
                                // listing decides for itself whether it cares.
                                Event::Playlog => {
                                    if tx.send(Update::Playlog).await.is_err() { return; }
                                }
                                // Library events carry their full replacement, so no
                                // snapshot read is needed to forward them.
                                Event::MediaItem { uri, item } => {
                                    if tx.send(Update::MediaItem { uri, item }).await.is_err() {
                                        return;
                                    }
                                }
                                // Rows under the library URI change at once;
                                // provider rows once the mappings are read.
                                Event::Favorite { uri, favorite } => {
                                    let item = Some(serde_json::json!({ "favorite": favorite }));
                                    if tx.send(Update::MediaItem { uri: uri.clone(), item }).await.is_err() {
                                        return;
                                    }
                                    favoriting.retain(|_, task| !task.finished());
                                    let (api, tx) = (api.clone(), tx.clone());
                                    favoriting.entry(uri.clone()).or_default().replace(tokio::spawn(async move {
                                        if let Some(update) = favorite_with_mappings(&api, &uri, favorite).await {
                                            let _ = tx.send(update).await;
                                        }
                                    }));
                                }
                            }
                            next = events.as_mut().and_then(|rx| rx.try_recv().ok());
                        }
                        if !stale.any() { continue; }
                    },
                    command = commands.recv() => {
                        let Some(command) = command else { break; };
                        if command.issued.elapsed() > Duration::from_secs(3)
                            && !matches!(
                                command.action,
                                Action::Browse { .. }
                                    | Action::Search(_)
                                    | Action::LoadPlaylists { .. }
                                    | Action::LoadChapters { .. }
                                    | Action::LoadBookmarks { .. }
                                    // Names the track, so it cannot hit another.
                                    | Action::EditPlaylist { .. }
                                    | Action::LoadDetails { .. }
                                    | Action::LoadTranscript { .. }
                                    | Action::LoadLyrics { .. }
                            )
                        {
                            let _ = tx.send(Update::Notice("Command expired; press the key again".into())).await;
                            continue;
                        }
                        if let Action::Search(query) = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            searching.replace(tokio::spawn(async move {
                                let result = api.search(&query).await.map_err(|e|e.to_string());
                                let _ = tx.send(Update::Search(query,result)).await;
                            }));
                            continue;
                        }
                        if let Action::Browse {generation, target} = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            browsing.replace(tokio::spawn(async move {
                                let result = api.browse(&target).await.map_err(|e|e.to_string());
                                let _ = tx.send(Update::Browse(generation,result)).await;
                            }));
                            continue;
                        }
                        if let Action::LoadPlaylists { uri } = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            playlists.replace(tokio::spawn(async move {
                                let result = api.editable_playlists().await.map_err(|e| e.to_string());
                                let _ = tx.send(Update::Playlists { uri, result }).await;
                            }));
                            continue;
                        }
                        if let Action::LoadTranscript { uri, item_id, provider } = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            playlists.replace(tokio::spawn(async move {
                                let result = api
                                    .command(
                                        "music/podcasts/podcast_episode_transcript",
                                        serde_json::json!({
                                            "item_id": item_id,
                                            "provider_instance_id_or_domain": provider,
                                        }),
                                    )
                                    .await
                                    .map_err(|e| e.to_string());
                                let _ = tx.send(Update::Transcript { uri, result }).await;
                            }));
                            continue;
                        }
                        if let Action::LoadLyrics { uri, .. } = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            playlists.replace(tokio::spawn(async move {
                                let result = api.lyrics(&uri).await.map_err(|e| e.to_string());
                                let _ = tx.send(Update::Transcript { uri, result }).await;
                            }));
                            continue;
                        }
                        if let Action::LoadDetails { uri, .. } = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            playlists.replace(tokio::spawn(async move {
                                let result = api.item(&uri).await.map_err(|e| e.to_string());
                                let _ = tx.send(Update::Details { uri, result }).await;
                            }));
                            continue;
                        }
                        if let Action::EditPlaylist { playlist_id, position, uri, change } = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            editing.replace(tokio::spawn(async move {
                                let result = api
                                    .edit_playlist(&playlist_id, position, &uri, change)
                                    .await
                                    .map_err(|e| e.to_string());
                                let _ = tx.send(Update::PlaylistEdited { playlist_id, change, result }).await;
                            }));
                            continue;
                        }
                        if let Action::LoadBookmarks { uri, copy } = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            playlists.replace(tokio::spawn(async move {
                                let result = api.bookmarks(&copy).await.map_err(|e| e.to_string());
                                let _ = tx.send(Update::Bookmarks { uri, copy, result }).await;
                            }));
                            continue;
                        }
                        if let Action::LoadChapters { uri } = command.action {
                            let (api, tx) = (api.clone(), tx.clone());
                            playlists.replace(tokio::spawn(async move {
                                let result = api
                                    .item(&uri)
                                    .await
                                    .map(|item| crate::chapters::parse(&item))
                                    .map_err(|e| e.to_string());
                                let _ = tx.send(Update::ChapterList { uri, result }).await;
                            }));
                            continue;
                        }
                        if !matches!(command.action, Action::Refresh) {
                            let result = execute(&api,command).await;
                            let notice = match result {
                                Ok(Some(notice)) => notice.into(),
                                // What it did shows on screen.
                                Ok(None) => String::new(),
                                Err(e) => format!("Command failed (not retried): {e}"),
                            };
                            if tx.send(Update::Notice(notice)).await.is_err() { break; }
                        }
                    }
                }
                // The player list and the selected queue are independent reads,
                // so they cost one round trip together rather than two in turn.
                let id = selected.borrow().clone();
                let wants_queue = stale.queue.then_some(id.as_deref()).flatten();
                let (players, queue) = match (stale.players, wants_queue) {
                    (true, Some(id)) => {
                        let (players, queue) = tokio::join!(api.players(), api.queue(id));
                        (Some(players), Some(queue.map_err(|e| e.to_string())))
                    }
                    (true, None) => (Some(api.players().await), None),
                    (false, Some(id)) => {
                        (None, Some(api.queue(id).await.map_err(|e| e.to_string())))
                    }
                    (false, None) => (None, None),
                };
                // Without an event stream nothing else says it became known.
                if api.schema() != schema {
                    schema = api.schema();
                    if let Some(schema) = schema {
                        if tx.send(Update::Schema(schema)).await.is_err() {
                            break;
                        }
                    }
                }
                if let Some(players) = players {
                    let players = match players {
                        Ok(players) => players,
                        Err(err) => {
                            if tx.send(Update::Offline(err.to_string())).await.is_err() {
                                break;
                            }
                            continue;
                        }
                    };
                    if tx.send(Update::Players(players)).await.is_err() {
                        break;
                    }
                }
                if let (Some(id), Some(queue)) = (id, queue) {
                    // Remember which queue is on screen so its events are the
                    // only ones that cost a read.
                    current = queue.as_ref().ok().map(|q| q.id.clone());
                    if let Some(pixels) = artwork {
                        let next = queue
                            .as_ref()
                            .ok()
                            .and_then(|q| crate::artwork::source(&q.details["current_item"]));
                        if next != cover {
                            cover = next.clone();
                            let (api, tx) = (api.clone(), tx.clone());
                            covering.replace(tokio::spawn(async move {
                                let art = match next {
                                    None => None,
                                    Some(source) => api.artwork_source(&source, pixels).await.ok(),
                                };
                                let _ = tx.send(Update::Artwork(art)).await;
                            }));
                        }
                    }
                    let chapters = queue
                        .as_ref()
                        .ok()
                        .map(|q| crate::chapters::source(&q.details))
                        .filter(|(uri, _)| *uri != chaptered);
                    if tx.send(Update::Queue(id, queue)).await.is_err() {
                        break;
                    }
                    // Sent after the snapshot naming the item, so the interface
                    // knows which item these belong to when they arrive.
                    if let Some((uri, source)) = chapters {
                        chaptered = uri.clone();
                        match source {
                            crate::chapters::Source::Known(chapters) => {
                                chaptering.cancel();
                                if tx.send(Update::Chapters { uri, chapters }).await.is_err() {
                                    break;
                                }
                            }
                            crate::chapters::Source::Fetch => {
                                let (api, tx) = (api.clone(), tx.clone());
                                chaptering.replace(tokio::spawn(async move {
                                    let chapters = api
                                        .item(&uri)
                                        .await
                                        .map(|item| crate::chapters::parse(&item))
                                        .unwrap_or_default();
                                    let _ = tx.send(Update::Chapters { uri, chapters }).await;
                                }));
                            }
                        }
                    }
                }
            }
        });
        Self {
            requests,
            selection,
            updates,
            task,
        }
    }
    pub async fn shutdown(self) {
        self.task.abort();
        let _ = self.task.await;
    }
}

async fn execute(api: &ApiClient, request: Request) -> anyhow::Result<Option<&'static str>> {
    let Request { player, action, .. } = request;
    match action {
        Action::MarkPlayed { item, played } => {
            api.mark_played(item, played).await?;
            Ok(Some(if played {
                "Marked as played"
            } else {
                "Marked as unplayed"
            }))
        }
        Action::Favorite {
            uri,
            media_type,
            library_id,
            favorite,
        } => {
            api.set_favorite(&uri, &media_type, library_id.as_deref(), favorite)
                .await?;
            Ok(Some(if favorite {
                "Added to favourites"
            } else {
                "Removed from favourites"
            }))
        }
        Action::AddToLibrary { uri } => {
            api.add_to_library(&uri).await?;
            Ok(Some("Added to library"))
        }
        Action::AddToPlaylist { playlist_id, uri } => {
            api.add_to_playlist(&playlist_id, &uri).await?;
            Ok(Some(
                "Added to playlist (the server finishes adding in the background)",
            ))
        }
        Action::CreatePlaylist { name, uri } => {
            api.create_playlist(&name, uri.as_deref()).await?;
            Ok(Some("Playlist created"))
        }
        Action::SetBookmark { copy, start, name } => {
            // The status alone does not say so, and it is the usual reason.
            api.set_bookmark(&copy, start, &name).await.map_err(|e| {
                anyhow::anyhow!("{e}; the book or podcast may have to be in your library")
            })?;
            Ok(Some("Bookmark saved"))
        }
        Action::RemoveBookmark { copy, start } => {
            api.remove_bookmark(&copy, start).await?;
            Ok(Some("Bookmark removed"))
        }
        action => {
            let player = player.ok_or_else(|| anyhow::anyhow!("No player selected"))?;
            // Only for what may change nothing in view.
            let done = match &action {
                Action::Enqueue(_) | Action::EnqueueMany(_) | Action::EnqueueFolder(_) => {
                    Some("Added to queue")
                }
                Action::PlayNext(_) => Some("Playing next"),
                Action::StartRadio(_) => Some("Radio started"),
                Action::Command(crate::controls::Command::Queue {
                    name: "save_as_playlist",
                    ..
                }) => Some("Queue saved as a playlist"),
                _ => None,
            };
            match action {
                Action::Toggle => api.control(&player, Control::Toggle).await?,
                Action::Next => api.control(&player, Control::Next).await?,
                Action::Previous => api.control(&player, Control::Previous).await?,
                // The interface resolves the target position, so holding the key
                // does not issue a queue request per keystroke.
                Action::Seek(position) => api.control(&player, Control::Seek(position)).await?,
                Action::Play(uri) => api.play_uri(&player, &uri).await?,
                Action::Enqueue(uri) => api.enqueue_uri(&player, &uri).await?,
                Action::PlayMany(uris) => api.play_uris(&player, &uris).await?,
                Action::EnqueueMany(uris) => api.enqueue_uris(&player, &uris).await?,
                Action::PlayFolder(target) => {
                    let uris = folder_uris(api, &target).await?;
                    api.play_uris(&player, &uris).await?;
                }
                Action::EnqueueFolder(target) => {
                    let uris = folder_uris(api, &target).await?;
                    api.enqueue_uris(&player, &uris).await?;
                }
                Action::PlayNext(uri) => api.play_next_uri(&player, &uri).await?,
                Action::PlayFrom { collection, start } => {
                    api.play_from(&player, &collection, &start).await?
                }
                Action::PlayChapter { uri, chapter } => {
                    api.play_chapter(&player, &uri, chapter).await?
                }
                Action::StartRadio(uri) => api.start_radio(&player, &uri).await?,
                Action::Command(command) => api.playback_command(&player, command).await?,
                _ => {}
            }
            Ok(done)
        }
    }
}

async fn folder_uris(
    api: &ApiClient,
    target: &crate::music::Target,
) -> anyhow::Result<Vec<String>> {
    let (items, _) = api.browse(target).await?;
    let uris: Vec<_> = items
        .into_iter()
        .filter(|item| item.available && item.playable && !item.uri.is_empty())
        .map(|item| item.uri)
        .collect();
    if uris.is_empty() {
        return Err(anyhow::anyhow!("Folder has no available playable items"));
    }
    Ok(uris)
}
