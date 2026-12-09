use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

// Preset palettes embedded at compile time.
const PRESET_VEXA: &str = include_str!("../themes/vexa.toml");
const PRESET_MOCHA: &str = include_str!("../themes/catppuccin-mocha.toml");
const PRESET_LATTE: &str = include_str!("../themes/catppuccin-latte.toml");
const PRESET_NORD: &str = include_str!("../themes/nord.toml");
const PRESET_GRUVBOX: &str = include_str!("../themes/gruvbox-dark.toml");
const PRESET_TOKYO: &str = include_str!("../themes/tokyo-night.toml");
const PRESET_DRACULA: &str = include_str!("../themes/dracula.toml");

#[derive(Debug, Error)]
pub enum PaletteError {
    #[error("invalid or unsupported shared palette")]
    Invalid,
    #[error("failed to read palette file: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to parse palette TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("failed to serialize palette: {0}")]
    Serialize(#[from] toml::ser::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Palette {
    pub colors: PaletteColors,
    #[serde(default = "default_fonts")]
    pub fonts: PaletteFonts,
    #[serde(default = "default_style")]
    pub style: PaletteStyle,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PaletteColors {
    pub background: String,
    pub foreground: String,
    pub accent: String,
    pub urgent: String,
    pub surface: String,
    pub overlay: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emphasis: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muted: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_primary_ink: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_foreground: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_separator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_active: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_inactive: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_active_text: Option<String>,
}

impl PaletteColors {
    pub fn card_background(&self) -> &str {
        self.card_background.as_deref().unwrap_or(&self.background)
    }

    pub fn control_border(&self) -> &str {
        self.control_border.as_deref().unwrap_or(&self.overlay)
    }

    pub fn control_primary_ink(&self) -> &str {
        self.control_primary_ink
            .as_deref()
            .unwrap_or(&self.background)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PaletteFonts {
    pub family: String,
    pub mono_family: String,
    pub size: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PaletteStyle {
    pub border_radius: f64,
    pub opacity: f64,
}

fn default_fonts() -> PaletteFonts {
    Palette::default().fonts
}
fn default_style() -> PaletteStyle {
    Palette::default().style
}

impl Default for Palette {
    fn default() -> Self {
        toml::from_str(PRESET_VEXA).expect("embedded Vexa palette")
    }
}

impl Palette {
    /// Return the default palette config path, respecting `XDG_CONFIG_HOME`.
    fn default_path() -> PathBuf {
        crate::hypr_config_dir().join("hyprcube-palette.toml")
    }

    /// Load a palette from the given path, or the default XDG path if `None`.
    pub fn load(path: Option<&Path>) -> Result<Self, PaletteError> {
        let path = match path {
            Some(p) => p.to_path_buf(),
            None => Self::default_path(),
        };
        let contents = std::fs::read_to_string(&path)?;
        let doc: toml::Table = toml::from_str(&contents)?;
        if doc
            .get("version")
            .is_some_and(|v| v.as_integer() != Some(1))
        {
            return Err(PaletteError::Invalid);
        }
        let palette: Palette = toml::from_str(&contents)?;
        let c = &palette.colors;
        if [
            &c.background,
            &c.foreground,
            &c.accent,
            &c.urgent,
            &c.surface,
            &c.overlay,
        ]
        .into_iter()
        .chain(
            [
                c.emphasis.as_ref(),
                c.muted.as_ref(),
                c.selection.as_ref(),
                c.control_primary_ink.as_ref(),
                c.control_border.as_ref(),
                c.card_background.as_ref(),
                c.panel_background.as_ref(),
                c.panel_foreground.as_ref(),
                c.panel_accent.as_ref(),
                c.panel_separator.as_ref(),
                c.panel_active.as_ref(),
                c.panel_inactive.as_ref(),
                c.panel_active_text.as_ref(),
            ]
            .into_iter()
            .flatten(),
        )
        .any(|s| crate::color::Color::from_hex(s).is_err())
            || !palette.fonts.size.is_finite()
            || !(1.0..=128.0).contains(&palette.fonts.size)
            || !palette.style.opacity.is_finite()
            || !palette.style.border_radius.is_finite()
        {
            return Err(PaletteError::Invalid);
        }
        Ok(palette)
    }

    /// Return all built-in preset palettes as `(name, palette)` pairs.
    /// Ordering matches the display order in the Appearance panel dropdown.
    pub fn builtin_presets() -> Vec<(&'static str, Palette)> {
        let parse = |s: &'static str| -> Palette { toml::from_str(s).unwrap_or_default() };
        vec![
            ("Vexa", parse(PRESET_VEXA)),
            ("Catppuccin Mocha", parse(PRESET_MOCHA)),
            ("Catppuccin Latte", parse(PRESET_LATTE)),
            ("Nord", parse(PRESET_NORD)),
            ("Gruvbox Dark", parse(PRESET_GRUVBOX)),
            ("Tokyo Night", parse(PRESET_TOKYO)),
            ("Dracula", parse(PRESET_DRACULA)),
        ]
    }

    /// Save the palette to the given path, or the default XDG path if `None`.
    pub fn save(&self, path: Option<&Path>) -> Result<(), PaletteError> {
        let path = match path {
            Some(p) => p.to_path_buf(),
            None => Self::default_path(),
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        use std::io::Write;
        let mut doc = match std::fs::read_to_string(&path) {
            Ok(src) => toml::from_str::<toml::Table>(&src)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml::Table::new(),
            Err(e) => return Err(e.into()),
        };
        if doc
            .get("version")
            .is_some_and(|v| v.as_integer() != Some(1))
        {
            return Err(PaletteError::Invalid);
        }
        doc.insert("version".into(), 1.into());
        // Switching to a six-role preset restores inherited values for optional roles.
        if let Some(colors) = doc.get_mut("colors").and_then(toml::Value::as_table_mut) {
            for key in [
                "emphasis",
                "muted",
                "selection",
                "control_primary_ink",
                "control_border",
                "card_background",
                "panel_background",
                "panel_foreground",
                "panel_accent",
                "panel_separator",
                "panel_active",
                "panel_inactive",
                "panel_active_text",
            ] {
                colors.remove(key);
            }
        }
        let encoded = toml::Table::try_from(self)?;
        for (name, section) in encoded {
            let entry = doc
                .entry(name)
                .or_insert_with(|| toml::Value::Table(toml::Table::new()));
            let dest = entry.as_table_mut().ok_or(PaletteError::Invalid)?;
            dest.extend(section.as_table().unwrap().clone());
        }
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        file.write_all(toml::to_string_pretty(&doc)?.as_bytes())?;
        file.persist(&path).map_err(|e| e.error)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instrument_roles_round_trip_and_reset_to_legacy_fallbacks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("palette.toml");
        let vexa = Palette::default();
        vexa.save(Some(&path)).unwrap();
        let colors = Palette::load(Some(&path)).unwrap().colors;
        assert_eq!(colors.card_background(), "#152238");
        assert_eq!(colors.control_border(), "#6a809e");
        assert_eq!(colors.control_primary_ink(), "#0b152b");

        let invalid = std::fs::read_to_string(&path)
            .unwrap()
            .replace("#152238", "bad color");
        std::fs::write(&path, invalid).unwrap();
        assert!(matches!(
            Palette::load(Some(&path)),
            Err(PaletteError::Invalid)
        ));

        let legacy: Palette =
            toml::from_str(include_str!("../tests/fixtures/palette-v1-legacy.toml")).unwrap();
        legacy.save(Some(&path)).unwrap();
        let colors = Palette::load(Some(&path)).unwrap().colors;
        assert!(colors.card_background.is_none());
        assert!(colors.control_border.is_none());
        assert!(colors.control_primary_ink.is_none());
        assert_eq!(colors.card_background(), colors.background);
        assert_eq!(colors.control_border(), colors.overlay);
        assert_eq!(colors.control_primary_ink(), colors.background);
    }

    #[test]
    fn shared_legacy_fixture_round_trips_and_rejects_bad_optional_roles() {
        let fixture = include_str!("../tests/fixtures/palette-v1-legacy.toml");
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("palette.toml");
        std::fs::write(&path, fixture).unwrap();
        let legacy = Palette::load(Some(&path)).unwrap();
        assert_eq!(legacy.colors.accent, "#1166cc88");
        assert!(legacy.colors.emphasis.is_none());

        Palette::default().save(Some(&path)).unwrap();
        assert_eq!(Palette::load(Some(&path)).unwrap(), Palette::default());
        legacy.save(Some(&path)).unwrap();
        assert_eq!(Palette::load(Some(&path)).unwrap(), legacy);
        let upgraded = std::fs::read_to_string(&path).unwrap();
        assert!(upgraded.contains("preserve me"));
        assert!(!upgraded.contains("panel_active_text"));
        std::fs::write(&path, format!("{upgraded}\n[unknown]\nnext=true")).unwrap();
        assert_eq!(Palette::load(Some(&path)).unwrap(), legacy);
        std::fs::write(
            &path,
            PRESET_VEXA.replace("emphasis = \"#6adefa\"", "emphasis = \"invalid\""),
        )
        .unwrap();
        assert!(Palette::load(Some(&path)).is_err());
    }

    #[test]
    fn legacy_palette_upgrade_preserves_colors_and_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("palette.toml");
        assert!(Palette::load(Some(&file)).is_err());
        let src = PRESET_NORD.replace("[colors]", "[colors]\nselection='#ffaa00'");
        std::fs::write(&file, &src).unwrap();
        let pal = Palette::load(Some(&file)).unwrap();
        pal.save(Some(&file)).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let encoded: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(encoded["version"].as_integer(), Some(1));
        assert_eq!(encoded["colors"]["selection"].as_str(), Some("#ffaa00"));
        assert_eq!(Palette::load(Some(&file)).unwrap(), pal);
        for bad in [
            src.replace("#2e3440", "☃abc"),
            format!("version=2\n{src}"),
            "broken=[".into(),
        ] {
            std::fs::write(&file, &bad).unwrap();
            assert!(Palette::load(Some(&file)).is_err());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), bad);
        }
    }

    #[test]
    fn toml_presets_parse_without_default_fallback_and_round_trip() {
        for source in [
            PRESET_MOCHA,
            PRESET_LATTE,
            PRESET_NORD,
            PRESET_GRUVBOX,
            PRESET_TOKYO,
            PRESET_DRACULA,
        ] {
            let palette: Palette = toml::from_str(source).unwrap();
            assert!(palette.fonts.size > 0.0);
            let encoded = toml::to_string_pretty(&palette).unwrap();
            assert_eq!(toml::from_str::<Palette>(&encoded).unwrap(), palette);
        }
        let mut palette = Palette::default();
        palette.fonts.family = "Snow 雪 \"quoted\"\nfont".into();
        let encoded = toml::to_string_pretty(&palette).unwrap();
        assert_eq!(toml::from_str::<Palette>(&encoded).unwrap(), palette);
    }
}
