//! Daily check against GitHub Releases for a newer MA-TUI version.
//!
//! Uses a single `HEAD` request to `/releases/latest` with redirects disabled
//! (avoiding GitHub API rate limits), inspired by `@RomRider`'s redirect-check
//! pattern (`02a442a`). Self-updating is intentionally omitted; the user is
//! shown a subtle in-UI badge and a release notice on exit.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RELEASES_LATEST: &str = "https://github.com/brdweb/ma-tui/releases/latest";
const RELEASE_TAG_BASE: &str = "https://github.com/brdweb/ma-tui/releases/tag/v";
/// Check at most once every 24 hours after a successful check.
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
/// Retry after 1 hour if the previous attempt failed (e.g. offline).
const RETRY_INTERVAL_SECS: u64 = 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    pub fn current() -> Option<Self> {
        Self::parse(env!("CARGO_PKG_VERSION"))
    }

    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        let rest = trimmed.strip_prefix('v').unwrap_or(trimmed);
        let mut parts = rest.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self(major, minor, patch))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Extract a release version from a GitHub `/releases/latest` `Location` header.
pub fn parse_redirect(location: &str) -> Option<Version> {
    let tag = location.rsplit_once("/releases/tag/")?.1;
    let tag = tag.split(['?', '#']).next()?;
    Version::parse(tag)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Flatpak,
    Packaged,
    Built,
    Own,
}

impl Origin {
    pub fn detect() -> Self {
        if Path::new("/.flatpak-info").exists() {
            return Self::Flatpak;
        }
        let Ok(exe) = std::env::current_exe() else {
            return Self::Own;
        };
        Self::from_path(&exe)
    }

    pub fn from_path(path: &Path) -> Self {
        let text = path.to_string_lossy();
        if text.starts_with("/app/") {
            Self::Flatpak
        } else if text.starts_with("/usr/")
            || text.starts_with("/nix/")
            || text.starts_with("/opt/")
        {
            Self::Packaged
        } else if text.contains("/target/debug/") || text.contains("/target/release/") {
            Self::Built
        } else {
            Self::Own
        }
    }
}

/// Format a concise release alert printed to the terminal on exit.
pub fn exit_notice(latest: Version, origin: Origin) -> String {
    let current = env!("CARGO_PKG_VERSION");
    let url = format!("{RELEASE_TAG_BASE}{latest}");
    let hint = match origin {
        Origin::Flatpak => "Update via Flatpak / Omapak, or download the release bundle:",
        Origin::Packaged => "Update via your package manager, or see the release notes:",
        Origin::Built => "Pull the latest release from Git, or see the release notes:",
        Origin::Own => "Download the latest release from GitHub:",
    };
    format!("MA-TUI v{latest} is available (currently v{current}).\n{hint}\n  {url}")
}

fn cache_path() -> Option<PathBuf> {
    if let Ok(state) = std::env::var("XDG_STATE_HOME") {
        if !state.is_empty() {
            return Some(PathBuf::from(state).join("ma-tui/update-check"));
        }
    }
    let home = std::env::var("HOME").ok()?;
    if home.is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join(".local/state/ma-tui/update-check"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CachedCheck {
    pub checked_at: u64,
    pub ok: bool,
    pub latest: Option<Version>,
}

pub fn read_cache(path: &Path) -> Option<CachedCheck> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let checked_at = lines.next()?.trim().parse().ok()?;
    let status = lines.next()?.trim();
    let ok = status == "ok";
    let latest = lines.next().and_then(Version::parse);
    Some(CachedCheck {
        checked_at,
        ok,
        latest,
    })
}

pub fn write_cache(path: &Path, entry: CachedCheck) {
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let status = if entry.ok { "ok" } else { "err" };
    let version = entry.latest.map_or_else(String::new, |v| v.to_string());
    let _ = std::fs::write(path, format!("{}\n{status}\n{version}\n", entry.checked_at));
}

pub fn should_check(cached: Option<CachedCheck>, now: u64) -> bool {
    let Some(entry) = cached else {
        return true;
    };
    let interval = if entry.ok {
        CHECK_INTERVAL_SECS
    } else {
        RETRY_INTERVAL_SECS
    };
    now.saturating_sub(entry.checked_at) >= interval
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Check GitHub Releases at most once per day and return `Some(latest)` when a
/// newer stable release exists. Never fails loudly when offline.
pub async fn check_in_background() -> Option<Version> {
    let current = Version::current()?;
    let now = unix_now();
    let path = cache_path();
    let cached = path.as_deref().and_then(read_cache);
    if !should_check(cached, now) {
        return cached
            .and_then(|entry| entry.latest)
            .filter(|latest| *latest > current);
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .user_agent(concat!("ma-tui/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let fetched = match client.head(RELEASES_LATEST).send().await {
        Ok(resp) => resp
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .and_then(parse_redirect),
        Err(_) => None,
    };
    let entry = match fetched {
        Some(latest) => CachedCheck {
            checked_at: now,
            ok: true,
            latest: Some(latest),
        },
        None => CachedCheck {
            checked_at: now,
            ok: false,
            latest: cached.and_then(|old| old.latest),
        },
    };
    if let Some(path) = path {
        write_cache(&path, entry);
    }
    entry.latest.filter(|latest| *latest > current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_versions() {
        assert_eq!(Version::parse("3.0.0"), Some(Version(3, 0, 0)));
        assert_eq!(Version::parse("v3.1.2"), Some(Version(3, 1, 2)));
        assert!(Version(3, 1, 0) > Version(3, 0, 9));
        assert!(Version::parse("v3.1.0-rc1").is_none());
        assert!(Version::parse("3.0").is_none());
        assert!(Version::parse("").is_none());
    }

    #[test]
    fn parses_github_latest_redirect_location() {
        assert_eq!(
            parse_redirect("https://github.com/brdweb/ma-tui/releases/tag/v3.1.0"),
            Some(Version(3, 1, 0))
        );
        assert_eq!(
            parse_redirect("https://github.com/brdweb/ma-tui/releases/tag/v3.2.1?ref=1"),
            Some(Version(3, 2, 1))
        );
        assert_eq!(
            parse_redirect("https://github.com/brdweb/ma-tui/releases"),
            None
        );
    }

    #[test]
    fn throttles_daily_on_success_and_hourly_on_failure() {
        let ok = CachedCheck {
            checked_at: 1_000,
            ok: true,
            latest: Some(Version(3, 0, 0)),
        };
        assert!(should_check(None, 1_000));
        assert!(!should_check(Some(ok), 1_000 + CHECK_INTERVAL_SECS - 1));
        assert!(should_check(Some(ok), 1_000 + CHECK_INTERVAL_SECS));

        let err = CachedCheck {
            checked_at: 1_000,
            ok: false,
            latest: None,
        };
        assert!(!should_check(Some(err), 1_000 + RETRY_INTERVAL_SECS - 1));
        assert!(should_check(Some(err), 1_000 + RETRY_INTERVAL_SECS));
    }

    #[test]
    fn detects_origin_and_formats_exit_notice() {
        assert_eq!(
            Origin::from_path(Path::new("/app/bin/ma-tui")),
            Origin::Flatpak
        );
        assert_eq!(
            Origin::from_path(Path::new("/usr/bin/ma-tui")),
            Origin::Packaged
        );
        assert_eq!(
            Origin::from_path(Path::new("/home/u/repo/target/release/ma-tui")),
            Origin::Built
        );
        assert_eq!(
            Origin::from_path(Path::new("/home/u/.local/bin/ma-tui")),
            Origin::Own
        );
        let notice = exit_notice(Version(9, 9, 9), Origin::Flatpak);
        assert!(notice.contains("v9.9.9"));
        assert!(notice.contains("https://github.com/brdweb/ma-tui/releases/tag/v9.9.9"));
        assert!(notice.contains("Flatpak"));
    }

    #[test]
    fn cache_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("ma-tui-update-{}", uuid::Uuid::new_v4()));
        let path = dir.join("update-check");
        let entry = CachedCheck {
            checked_at: 1_700_000_000,
            ok: true,
            latest: Some(Version(3, 1, 0)),
        };
        write_cache(&path, entry);
        assert_eq!(read_cache(&path), Some(entry));
        let _ = std::fs::remove_dir_all(dir);
    }
}
