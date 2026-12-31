//! Read MA-TUI's own palette file or Omarchy's, without changing desktop settings or installing hooks.
use anyhow::Result;
use ratatui::style::{Color, Modifier, Style};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Color,
    pub foreground: Color,
    pub accent: Color,
    pub secondary: Color,
    pub selection: Color,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            background: Color::Reset,
            foreground: Color::Reset,
            accent: Color::Cyan,
            secondary: Color::Gray,
            selection: Color::DarkGray,
        }
    }
}

/// Parse a `#RRGGBB` / `RRGGBB` color or one of the terminal-default keywords.
pub fn parse_color(value: &str) -> Option<Color> {
    let value = value.trim();
    // The terminal's own: see-through as a background, and its normal text
    // colour as a foreground.
    if ["", "default", "none", "transparent"]
        .iter()
        .any(|word| value.eq_ignore_ascii_case(word))
    {
        return Some(Color::Reset);
    }
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// Preview color for a Settings field: blank inherits (`None`), valid values
/// return their color, and invalid strings return `None`.
pub fn preview(value: &str) -> Option<Color> {
    if value.trim().is_empty() {
        None
    } else {
        parse_color(value)
    }
}

fn color_field(values: &toml::Value, keys: &[&str]) -> Option<Color> {
    keys.iter()
        .find_map(|key| parse_color(values.get(key)?.as_str()?))
}

impl Palette {
    pub fn parse(text: &str) -> Option<Self> {
        let values: toml::Value = toml::from_str(text).ok()?;
        let foreground = color_field(&values, &["foreground", "fg"])?;
        Some(Self {
            background: color_field(&values, &["background", "bg"])?,
            foreground,
            accent: color_field(&values, &["accent", "blue", "color4"]).unwrap_or(foreground),
            secondary: color_field(
                &values,
                &["light_foreground", "bright_foreground", "foreground", "fg"],
            )
            .unwrap_or(foreground),
            selection: color_field(
                &values,
                &[
                    "selection",
                    "selection_background",
                    "lighter_background",
                    "color8",
                ],
            )
            .unwrap_or(Color::DarkGray),
        })
    }

    /// Text on a bar of the accent colour. It is normally written in the
    /// background colour, which cannot be done with a transparent one.
    pub fn filled(&self) -> Style {
        let style = Style::default().add_modifier(Modifier::BOLD);
        let text = match (self.background, self.accent) {
            (_, Color::Reset) => return style.add_modifier(Modifier::REVERSED),
            (Color::Reset, Color::Rgb(r, g, b)) => {
                let light = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b);
                if light >= 128_000 {
                    Color::Black
                } else {
                    Color::White
                }
            }
            (background, _) => background,
        };
        style.fg(text).bg(self.accent)
    }

    /// The row of the cursor, where the accent does not mark it.
    pub fn selected(&self) -> Style {
        match self.selection {
            Color::Reset => Style::default().add_modifier(Modifier::BOLD),
            selection => Style::default().bg(selection),
        }
    }
}

/// Partial palette overrides stored in MA-TUI's own `colors.toml`.
struct PaletteOverrides {
    background: Option<Color>,
    foreground: Option<Color>,
    accent: Option<Color>,
    secondary: Option<Color>,
    selection: Option<Color>,
}

impl PaletteOverrides {
    fn parse(text: &str) -> Option<Self> {
        let values: toml::Value = toml::from_str(text).ok()?;
        let table = values.as_table()?;
        let slot = |keys: &[&str]| -> Option<Option<Color>> {
            for key in keys {
                if let Some(value) = table.get(*key) {
                    return Some(parse_color(value.as_str()?));
                }
            }
            Some(None)
        };
        let background = slot(&["background", "bg"])?;
        let foreground = slot(&["foreground", "fg"])?;
        let accent = slot(&["accent", "blue", "color4"])?;
        let secondary = slot(&["light_foreground", "bright_foreground"])?;
        let selection = slot(&[
            "selection",
            "selection_background",
            "lighter_background",
            "color8",
        ])?;
        if [background, foreground, accent, secondary, selection]
            .iter()
            .all(Option::is_none)
        {
            return None;
        }
        Some(Self {
            background,
            foreground,
            accent,
            secondary,
            selection,
        })
    }

    fn apply(self, mut base: Palette) -> Palette {
        if let Some(color) = self.background {
            base.background = color;
        }
        if let Some(color) = self.foreground {
            base.foreground = color;
        }
        if let Some(color) = self.accent {
            base.accent = color;
        }
        if let Some(color) = self.secondary {
            base.secondary = color;
        }
        if let Some(color) = self.selection {
            base.selection = color;
        }
        base
    }
}

/// Editable custom palette entries for `$XDG_CONFIG_HOME/ma-tui/colors.toml`.
/// Each field is blank (inherit), `"default"` (terminal color), or `#RRGGBB`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomColors {
    pub background: String,
    pub foreground: String,
    pub accent: String,
    pub secondary: String,
    pub selection: String,
}

impl CustomColors {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn parse(text: &str) -> Self {
        let Ok(values) = toml::from_str::<toml::Value>(text) else {
            return Self::default();
        };
        let slot = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| values.get(key)?.as_str())
                .map(|raw| {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        "default".to_owned()
                    } else {
                        trimmed.to_owned()
                    }
                })
                .unwrap_or_default()
        };
        Self {
            background: slot(&["background", "bg"]),
            foreground: slot(&["foreground", "fg"]),
            accent: slot(&["accent", "blue", "color4"]),
            secondary: slot(&["light_foreground", "bright_foreground"]),
            selection: slot(&[
                "selection",
                "selection_background",
                "lighter_background",
                "color8",
            ]),
        }
    }

    pub fn is_empty(&self) -> bool {
        [
            &self.background,
            &self.foreground,
            &self.accent,
            &self.secondary,
            &self.selection,
        ]
        .iter()
        .all(|value| value.trim().is_empty())
    }

    pub fn validate(&self) -> std::result::Result<(), &'static str> {
        for value in [
            &self.background,
            &self.foreground,
            &self.accent,
            &self.secondary,
            &self.selection,
        ] {
            if !value.trim().is_empty() && parse_color(value).is_none() {
                return Err("Colors must be #RRGGBB, default, or blank");
            }
        }
        Ok(())
    }

    pub fn to_toml(&self) -> std::result::Result<Option<String>, &'static str> {
        self.validate()?;
        let normalize = |value: &str| -> String {
            let trimmed = value.trim();
            if ["default", "none", "transparent"]
                .iter()
                .any(|word| trimmed.eq_ignore_ascii_case(word))
            {
                "default".into()
            } else {
                format!(
                    "#{}",
                    trimmed.strip_prefix('#').unwrap_or(trimmed).to_lowercase()
                )
            }
        };
        let mut lines = Vec::new();
        for (key, value) in [
            ("background", &self.background),
            ("foreground", &self.foreground),
            ("accent", &self.accent),
            ("light_foreground", &self.secondary),
            ("selection", &self.selection),
        ] {
            if !value.trim().is_empty() {
                lines.push(format!("{key} = \"{}\"", normalize(value)));
            }
        }
        if lines.is_empty() {
            Ok(None)
        } else {
            Ok(Some(format!("{}\n", lines.join("\n"))))
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let Some(text) = self.to_toml().map_err(anyhow::Error::msg)? else {
            match std::fs::remove_file(path) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => anyhow::bail!("Could not remove custom colors"),
            }
            return Ok(());
        };
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let temp = parent.join(format!(".ma-tui-colors-{}.tmp", uuid::Uuid::new_v4()));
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
        result.map_err(|_| anyhow::anyhow!("Could not save custom colors"))
    }
}

/// Where a palette may be, first match first.
pub fn paths() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return vec![];
    };
    let state = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/state"));
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    paths_in(&home, &state, &config)
}

/// A file of MA-TUI's own wins: whoever writes one wants it used.
pub fn paths_in(home: &Path, state: &Path, config: &Path) -> Vec<PathBuf> {
    vec![
        config.join("ma-tui/colors.toml"),
        state.join("omarchy/current/theme/colors.toml"),
        home.join(".local/state/omarchy/current/theme/colors.toml"),
        config.join("omarchy/current/theme/colors.toml"),
    ]
}

/// The path of MA-TUI's own custom colors file, when `HOME` is set.
pub fn custom_path() -> Option<PathBuf> {
    paths().into_iter().next()
}

fn first_full(paths: &[PathBuf]) -> Option<Palette> {
    for path in paths {
        if let Some(next) = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| Palette::parse(&s))
        {
            return Some(next);
        }
    }
    None
}

/// Reopen the path each time: theme changes replace directories/symlinks.
/// Keep the last valid palette while the next theme is being written.
pub fn reload(palette: &mut Palette, paths: &[PathBuf]) {
    if let Some((own, fallbacks)) = paths.split_first() {
        if let Ok(text) = std::fs::read_to_string(own) {
            if let Some(full) = Palette::parse(&text) {
                *palette = full;
            } else if let Some(overrides) = PaletteOverrides::parse(&text) {
                let base = first_full(fallbacks).unwrap_or_default();
                *palette = overrides.apply(base);
            }
            return;
        }
        if let Some(next) = first_full(fallbacks) {
            *palette = next;
        }
    }
}
