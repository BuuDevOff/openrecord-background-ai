//! What the user can set, in `settings.json` in the plugin's data folder:
//! OpenRecord has no settings for the filters of plugins yet.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

/// The file, in the data folder.
pub const FILE: &str = "settings.json";

/// The largest file read.
const LARGEST: u64 = 64 * 1024;

/// What stands behind the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Background {
    Transparent,
    Blur,
    Color,
    Picture,
}

/// How much work the plugin takes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Performance,
    Balanced,
    Quality,
}

impl Mode {
    /// The long side of the small picture masks are fitted to, in pixels.
    #[must_use]
    pub const fn long_side(self) -> usize {
        match self {
            Self::Performance => 256,
            Self::Balanced => 384,
            Self::Quality => 512,
        }
    }

    /// The shortest time from one mask to the next, in microseconds. With a
    /// camera at 30 pictures a second: every third picture, every other one,
    /// each one. Between two masks the last one is drawn again.
    #[must_use]
    pub const fn interval_us(self) -> u64 {
        match self {
            Self::Performance => 100_000,
            Self::Balanced => 66_000,
            Self::Quality => 33_000,
        }
    }

    /// The model rests this many times as long as it worked.
    #[must_use]
    pub const fn rest(self) -> u32 {
        match self {
            Self::Performance => 3,
            Self::Balanced => 1,
            Self::Quality => 0,
        }
    }
}

/// The settings, for every source the plugin filters.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub background: Background,
    /// 0 to 1.
    pub blur: f32,
    pub color: [u8; 3],
    /// A file, in the data folder unless its path is whole.
    pub picture: String,
    /// 0 to 1.
    pub sensitivity: f32,
    /// 0 to 1.
    pub feather: f32,
    /// 0 to 1.
    pub smoothing: f32,
    /// Whether masks are fitted to the edges of the picture.
    pub edges: bool,
    pub mode: Mode,
    /// The long side of what the model is given, in pixels; 0 for the one of
    /// the mode. Only for a model that takes any size.
    pub inference_size: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            background: Background::Blur,
            blur: 0.5,
            color: [0, 177, 64],
            picture: String::new(),
            sensitivity: 0.5,
            feather: 0.3,
            smoothing: 0.5,
            edges: true,
            mode: Mode::Balanced,
            inference_size: 0,
        }
    }
}

/// The file as it is first written.
const FIRST: &str = r##"{
  "background": "blur",
  "blur": 50,
  "color": "#00b140",
  "picture": "",
  "sensitivity": 50,
  "feather": 30,
  "smoothing": 50,
  "edges": true,
  "mode": "balanced",
  "inference-size": 0
}
"##;

impl Settings {
    /// The settings of `values`, by key, and the keys whose value is not one
    /// of theirs, which keep their first value. A key left out has it too.
    #[must_use]
    pub fn read(values: &BTreeMap<String, String>) -> (Self, Vec<String>) {
        let mut settings = Self::default();
        let mut wrong = Vec::new();
        for (key, value) in values {
            if settings.set(key, value).is_none() {
                wrong.push(key.clone());
            }
        }
        (settings, wrong)
    }

    fn set(&mut self, key: &str, value: &str) -> Option<()> {
        match key {
            "background" => {
                self.background = match value {
                    "transparent" => Background::Transparent,
                    "blur" => Background::Blur,
                    "color" => Background::Color,
                    "picture" => Background::Picture,
                    _ => return None,
                }
            }
            "mode" => {
                self.mode = match value {
                    "performance" => Mode::Performance,
                    "balanced" => Mode::Balanced,
                    "quality" => Mode::Quality,
                    _ => return None,
                }
            }
            "blur" => self.blur = share(value)?,
            "sensitivity" => self.sensitivity = share(value)?,
            "feather" => self.feather = share(value)?,
            "smoothing" => self.smoothing = share(value)?,
            "edges" => self.edges = value.parse().ok()?,
            "color" => self.color = color(value)?,
            "picture" => value.clone_into(&mut self.picture),
            "inference-size" => {
                let size = value.parse().ok();
                self.inference_size = size.filter(|size| matches!(size, 0 | 64..=1024))?;
            }
            _ => return None,
        }
        Some(())
    }
}

/// A number from 0 to 100, as a part of one.
fn share(value: &str) -> Option<f32> {
    let value: f32 = value.parse().ok()?;
    (0.0..=100.0).contains(&value).then_some(value / 100.0)
}

/// `#rrggbb`. Two more digits, a transparency, are left aside.
fn color(value: &str) -> Option<[u8; 3]> {
    let digits = value.strip_prefix('#')?;
    let whole = matches!(digits.len(), 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit());
    let number = u32::from_str_radix(whole.then_some(digits)?.get(..6)?, 16).ok()?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some([red, green, blue])
}

/// Which state of a file this is: enough to tell that it was changed.
pub type Stamp = Option<(SystemTime, u64)>;

/// The state of `file`, `None` when there is none.
#[must_use]
pub fn stamp(file: &Path) -> Stamp {
    let found = fs::metadata(file).ok().filter(fs::Metadata::is_file)?;
    Some((found.modified().ok()?, found.len()))
}

/// The settings file, read again when it changed.
#[derive(Debug)]
pub struct SettingsFile {
    path: PathBuf,
    seen: Stamp,
}

/// What a look at the file gave.
#[derive(Debug, PartialEq)]
pub enum Looked {
    Same,
    /// The settings, and the keys that were wrong.
    Changed(Box<Settings>, Vec<String>),
    /// It is not JSON, or not an object of plain values: the settings stay.
    Unreadable,
}

impl SettingsFile {
    /// The one of `folder`, written with the first settings when it is
    /// missing. Without a right to write, the first settings hold.
    #[must_use]
    pub fn of(folder: &Path) -> Self {
        let path = folder.join(FILE);
        // Only when there is none: one written meanwhile is never replaced.
        let new = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        if let Ok(mut file) = new {
            let _ = io::Write::write_all(&mut file, FIRST.as_bytes());
        }
        Self { path, seen: None }
    }

    /// Read the file, if it is not as it was at the last look.
    pub fn look(&mut self) -> Looked {
        let now = stamp(&self.path);
        if now == self.seen {
            return Looked::Same;
        }
        self.seen = now;
        match values(&self.path, now) {
            Ok(values) => {
                let (settings, wrong) = Settings::read(&values);
                Looked::Changed(Box::new(settings), wrong)
            }
            Err(_) => Looked::Unreadable,
        }
    }
}

/// The values of the file by key, as texts.
fn values(path: &Path, stamp: Stamp) -> io::Result<BTreeMap<String, String>> {
    if stamp.is_none_or(|(_, length)| length > LARGEST) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let text = fs::read_to_string(path)?;
    // Some editors put a mark before the text.
    let read = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let Value::Object(object) = read else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let text = |value| match value {
        Value::String(text) => Ok::<_, io::Error>(text),
        Value::Bool(_) | Value::Number(_) => Ok(value.to_string()),
        _ => Err(io::ErrorKind::InvalidData.into()),
    };
    let values = object.into_iter();
    values.map(|(key, value)| Ok((key, text(value)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(values: &[(&str, &str)]) -> (Settings, Vec<String>) {
        let own = |(key, value): &(&str, &str)| (key.to_string(), value.to_string());
        Settings::read(&values.iter().map(own).collect())
    }

    #[test]
    fn each_setting_is_read_and_a_wrong_one_is_named() {
        let (settings, wrong) = read(&[
            ("background", "color"),
            ("color", "#ff8000"),
            ("mode", "quality"),
            ("sensitivity", "75"),
            ("edges", "false"),
            ("inference-size", "320"),
        ]);
        assert!(wrong.is_empty());
        assert_eq!(settings.background, Background::Color);
        assert_eq!(settings.color, [255, 128, 0]);
        assert_eq!(settings.mode, Mode::Quality);
        assert!((settings.sensitivity - 0.75).abs() < 1e-6);
        assert!(!settings.edges);
        assert_eq!(settings.inference_size, 320);

        let (settings, wrong) = read(&[
            ("blur", "101"),
            ("color", "#ff80"),
            ("feather", "NaN"),
            ("inference-size", "9000"),
            ("mood", "blue"),
        ]);
        assert_eq!(settings, Settings::default());
        assert_eq!(wrong.len(), 5);
    }

    #[test]
    fn the_file_is_written_once_then_read_when_it_changes() {
        let folder = std::env::temp_dir().join(format!("or-bg-set-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let mut file = SettingsFile::of(&folder);
        let first = Looked::Changed(Box::default(), Vec::new());
        assert_eq!(file.look(), first, "what is written is the default");
        assert_eq!(file.look(), Looked::Same);
        fs::write(
            folder.join(FILE),
            "\u{feff}{\"background\": \"transparent\"}",
        )
        .unwrap();
        let Looked::Changed(settings, wrong) = file.look() else {
            panic!("not seen");
        };
        assert_eq!(settings.background, Background::Transparent);
        assert!(wrong.is_empty());
        fs::write(folder.join(FILE), "{\"background\": ").unwrap();
        assert_eq!(file.look(), Looked::Unreadable);
        assert_eq!(file.look(), Looked::Same);
        // Never written over.
        let _ = SettingsFile::of(&folder);
        assert!(fs::read_to_string(folder.join(FILE)).unwrap().len() < 20);
        fs::remove_dir_all(&folder).unwrap();
    }
}
