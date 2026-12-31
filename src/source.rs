//! Where an item comes from: the music providers that have it, shown as a code
//! or by name.
use ratatui::style::Color;
use serde_json::Value;

type Known = (&'static str, &'static str, &'static str, (u8, u8, u8));

/// Domain, name, code and colour of every music provider of Music Assistant 2.10
/// to 2.12, and of the plugins that can be a source. What plays from the own
/// network comes first, as that is what Music Assistant prefers.
const KNOWN: [Known; 80] = [
    ("filesystem_local", "Local files", "FS", (150, 150, 160)),
    ("filesystem_smb", "Network share", "SM", (150, 150, 160)),
    ("filesystem_nfs", "NFS share", "NF", (150, 150, 160)),
    ("webdav", "WebDAV", "WD", (150, 150, 160)),
    ("plex", "Plex", "PX", (229, 160, 13)),
    ("jellyfin", "Jellyfin", "JF", (170, 92, 195)),
    ("emby", "Emby", "EM", (82, 181, 75)),
    ("opensubsonic", "Subsonic", "SU", (70, 150, 220)),
    ("audiobookshelf", "Audiobookshelf", "AS", (205, 160, 110)),
    ("bookorbit", "BookOrbit", "BO", (205, 160, 110)),
    ("teddycloud", "TeddyCloud", "TC", (225, 90, 90)),
    (
        "filesystem_google_drive",
        "Google Drive",
        "GD",
        (65, 150, 245),
    ),
    ("filesystem_onedrive", "OneDrive", "OD", (40, 140, 220)),
    (
        "filesystem_yandex_disk",
        "Yandex Disk",
        "YD",
        (235, 180, 40),
    ),
    ("ibroadcast", "iBroadcast", "IB", (90, 170, 200)),
    ("spotify", "Spotify", "SP", (30, 185, 84)),
    ("qobuz", "Qobuz", "QO", (70, 150, 220)),
    ("tidal", "Tidal", "TI", (60, 180, 190)),
    ("deezer", "Deezer", "DZ", (162, 88, 245)),
    ("apple_music", "Apple Music", "AM", (250, 80, 100)),
    ("ytmusic", "YouTube Music", "YT", (240, 70, 70)),
    ("soundcloud", "SoundCloud", "SC", (255, 120, 30)),
    ("bandcamp", "Bandcamp", "BC", (60, 160, 185)),
    ("pandora", "Pandora", "PA", (60, 130, 240)),
    ("yandex_music", "Yandex Music", "YA", (235, 180, 40)),
    ("kion_music", "KION Music", "KI", (235, 80, 130)),
    ("zvuk_music", "Zvuk Music", "ZV", (120, 200, 70)),
    (
        "neteasecloudmusic",
        "NetEase Cloud Music",
        "NE",
        (235, 70, 65),
    ),
    ("qqmusic", "QQ Music", "QQ", (50, 190, 120)),
    ("feiniu_music", "FeiNiu Music", "FN", (80, 140, 240)),
    ("musicme", "MusicMe", "MM", (240, 120, 60)),
    ("nicovideo", "niconico", "NI", (150, 150, 160)),
    ("telmore", "Telmore Musik", "TE", (110, 120, 240)),
    ("yousee", "YouSee Musik", "YS", (70, 190, 120)),
    ("nugs", "Nugs.net", "NU", (225, 80, 70)),
    ("phishin", "Phish.in", "PH", (80, 170, 190)),
    (
        "internet_archive",
        "Internet Archive",
        "IA",
        (150, 150, 160),
    ),
    ("audible", "Audible", "AU", (245, 150, 30)),
    ("storytel", "Storytel", "ST", (255, 100, 60)),
    ("yoto", "Yoto", "YO", (245, 110, 70)),
    ("podcastfeed", "Podcast feed", "PF", (170, 110, 220)),
    ("podcast_index", "Podcast Index", "PI", (225, 70, 70)),
    ("itunes_podcasts", "iTunes podcasts", "IT", (170, 110, 220)),
    ("pocketcasts", "Pocket Casts", "PC", (240, 70, 60)),
    ("overcast", "Overcast", "OC", (250, 125, 15)),
    ("gpodder", "gPodder", "GP", (120, 180, 80)),
    ("radiobrowser", "RadioBrowser", "RB", (70, 150, 220)),
    ("tunein", "TuneIn", "TU", (50, 185, 170)),
    ("iheartradio", "iHeartRadio", "IH", (225, 60, 80)),
    ("siriusxm", "SiriusXM", "SX", (70, 110, 230)),
    ("somafm", "SomaFM", "SF", (210, 90, 90)),
    ("radioparadise", "Radio Paradise", "RP", (210, 150, 60)),
    (
        "digitally_incorporated",
        "DI.FM network",
        "DI",
        (60, 150, 230),
    ),
    ("global_player", "Global Player", "GL", (110, 120, 240)),
    ("bbc_sounds", "BBC Sounds", "BB", (255, 110, 40)),
    ("ard_audiothek", "ARD Sounds", "AR", (70, 130, 220)),
    ("orf_radiothek", "ORF Radiothek", "OR", (225, 70, 75)),
    ("abc_radio_network", "ABC Radio", "AB", (80, 170, 210)),
    ("cbc_listen", "CBC Listen", "CB", (230, 75, 70)),
    ("dr_lyd", "DR LYD", "DR", (235, 80, 90)),
    ("sverigesradio", "Sveriges Radio", "SR", (80, 150, 220)),
    ("vrt_max", "VRT MAX", "VR", (90, 180, 200)),
    ("fip", "FIP", "FI", (225, 60, 130)),
    ("nts", "NTS Radio", "NT", (150, 150, 160)),
    ("mammamiradio", "Mamma Mi Radio", "MR", (90, 180, 100)),
    ("sunshine_live", "Sunshine Live", "SL", (240, 190, 50)),
    ("ambient_sounds", "Ambient Sounds", "AT", (90, 180, 140)),
    ("rain_mood", "Rainy Mood", "RM", (100, 150, 200)),
    ("spotify_connect", "Spotify Connect", "SO", (30, 185, 84)),
    ("plex_connect", "Plex Connect", "PL", (229, 160, 13)),
    ("yandex_ynison", "Yandex Connect", "YC", (235, 180, 40)),
    ("airplay_receiver", "AirPlay", "AP", (110, 160, 230)),
    ("ariacast_receiver", "AriaCast", "AC", (110, 160, 230)),
    ("vban_receiver", "VBAN", "VB", (110, 160, 230)),
    ("sendspin_source", "Sendspin source", "SS", (110, 160, 230)),
    ("radio_playlist", "Endless mix", "EX", (60, 170, 220)),
    ("smart_playlist", "Smart playlist", "SY", (60, 170, 220)),
    ("ai_radio", "AI Radio", "AI", (60, 170, 220)),
    ("test", "Test provider", "TT", (150, 150, 160)),
    ("builtin", "Music Assistant", "MA", (60, 170, 220)),
];

/// The provider's domain. An instance is called `domain--something`.
fn domain(provider: &str) -> &str {
    provider.split("--").next().unwrap_or_default()
}

fn known(domain: &str) -> Option<usize> {
    KNOWN.iter().position(|(name, ..)| *name == domain)
}

/// The domains of the providers that have `item`, the preferred one first.
pub fn of(item: &Value) -> Vec<String> {
    let mappings = item["provider_mappings"].as_array();
    let listed = |all: bool| -> Vec<String> {
        mappings
            .into_iter()
            .flatten()
            .filter(|mapping| all || mapping["available"] != false)
            .filter_map(|mapping| mapping["provider_domain"].as_str())
            .map(clean)
            .collect()
    };
    let mut found = listed(false);
    if found.is_empty() {
        found = listed(true);
    }
    if found.is_empty() {
        // A short entry says no more than which provider it is from.
        let provider = item["provider"].as_str().map(domain).unwrap_or_default();
        if provider != "library" {
            found.push(clean(provider));
        }
    }
    found.retain(|domain| !domain.is_empty());
    // The server keeps them in no particular order.
    found.sort_by(|a, b| {
        let place = |domain: &str| known(domain).unwrap_or(KNOWN.len());
        (place(a), a).cmp(&(place(b), b))
    });
    found.dedup();
    found
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// The provider that the current item of a queue plays from.
pub fn playing(queue: &Value) -> Option<String> {
    let current = &queue["current_item"];
    let provider = current["streamdetails"]["provider"].as_str()?;
    let mappings = current["media_item"]["provider_mappings"].as_array();
    let named = mappings.into_iter().flatten().find_map(|mapping| {
        (mapping["provider_instance"] == provider).then(|| mapping["provider_domain"].as_str())?
    });
    Some(clean(named.unwrap_or(domain(provider)))).filter(|domain| !domain.is_empty())
}

pub fn name(domain: &str) -> String {
    if let Some(index) = known(domain) {
        return KNOWN[index].1.into();
    }
    // One not listed here still reads better as words.
    let words = domain.split('_').filter(|word| !word.is_empty());
    words
        .map(|word| {
            let mut letters = word.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Two letters for the first source, and a plus if there are others.
pub fn code(sources: &[String]) -> String {
    let Some(first) = sources.first() else {
        return String::new();
    };
    let code = match known(first) {
        Some(index) => KNOWN[index].2.to_owned(),
        None => first
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(2)
            .collect::<String>()
            .to_uppercase(),
    };
    format!("{code}{}", if sources.len() > 1 { "+" } else { "" })
}

/// The name of the first source, and how many others there are.
pub fn label(sources: &[String]) -> String {
    match sources {
        [] => String::new(),
        [one] => name(one),
        [first, others @ ..] => format!("{} +{}", name(first), others.len()),
    }
}

/// All of them by name.
pub fn names(sources: &[String]) -> String {
    let mut names: Vec<_> = sources.iter().map(|source| name(source)).collect();
    names.dedup();
    names.join(", ")
}

/// The colour of the first source, if it has one of its own.
pub fn colour(sources: &[String]) -> Option<Color> {
    let (.., (r, g, b)) = KNOWN[known(sources.first()?)?];
    Some(Color::Rgb(r, g, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sources_come_from_the_mappings_with_the_own_network_first() {
        let mapping = |domain: &str, available: bool| {
            json!({"provider_domain": domain, "provider_instance": format!("{domain}--x"),
                "available": available})
        };
        let item = json!({"provider": "library", "provider_mappings": [
            mapping("spotify", true), mapping("some_new_one", true), mapping("plex", true),
            mapping("tidal", false), mapping("spotify", true)]});
        let found = of(&item);
        assert_eq!(found, ["plex", "spotify", "some_new_one"]);
        assert_eq!(code(&found), "PX+");
        assert_eq!(label(&found), "Plex +2");
        assert_eq!(names(&found), "Plex, Spotify, Some New One");
        // One that is away is still where the item is from.
        let away = json!({"provider_mappings": [mapping("tidal", false)]});
        assert_eq!(of(&away), ["tidal"]);
        // Short entries name only their provider.
        assert_eq!(
            of(&json!({"provider": "opensubsonic--ab"})),
            ["opensubsonic"]
        );
        assert!(of(&json!({"provider": "library"})).is_empty());
        assert!(of(&json!({})).is_empty());
        assert_eq!(code(&["some_new_one".into()]), "SO");
        assert!(colour(&["some_new_one".into()]).is_none());
    }

    #[test]
    fn every_provider_has_a_code_of_its_own() {
        for (index, (domain, name, code, _)) in KNOWN.iter().enumerate() {
            assert!(code.len() == 2 && !name.is_empty(), "{domain}");
            for (other, _, other_code, _) in &KNOWN[index + 1..] {
                assert!(domain != other && code != other_code, "{domain} {other}");
            }
        }
    }

    #[test]
    fn the_playing_source_is_the_stream_rather_than_the_first_mapping() {
        let queue = |provider: &str| {
            json!({"current_item": {"streamdetails": {"provider": provider},
                "media_item": {"provider_mappings": [
                    {"provider_domain": "plex", "provider_instance": "home"},
                    {"provider_domain": "spotify", "provider_instance": "spotify--x"}]}}})
        };
        assert_eq!(playing(&queue("home")).as_deref(), Some("plex"));
        assert_eq!(playing(&queue("spotify--x")).as_deref(), Some("spotify"));
        assert_eq!(playing(&queue("tidal--y")).as_deref(), Some("tidal"));
        assert_eq!(playing(&json!({})), None);
    }
}
