use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Item {
    Menu,
    Cpu,
    Gpu,
    Ram,
    Clock,
    Network,
    Sound,
    Battery,
    Bell,
    #[serde(skip)]
    Music,
}
#[derive(Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Date {
    #[default]
    Short,
    Numeric,
    Full,
    Iso,
    Hidden,
}
#[derive(Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Time {
    #[default]
    H24,
    H12,
    Hidden,
}
#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub language: crate::i18n::Language,
    #[serde(default = "music_default")]
    pub music: bool,
    #[serde(default)]
    pub music_transparency: u8,
    #[serde(default = "music_default")]
    pub music_artist: bool,
    #[serde(default = "music_default")]
    pub music_modes: bool,
    #[serde(default = "music_default")]
    pub music_volume: bool,
    #[serde(default)]
    pub date: Date,
    #[serde(default)]
    pub time: Time,
    #[serde(default)]
    pub weekday: bool,
    #[serde(default)]
    pub seconds: bool,
    #[serde(default)]
    pub load_bars: [bool; 3],
    #[serde(default)]
    pub temperatures: [bool; 3],
    #[serde(default)]
    pub taskbar_transparency: u8,
    #[serde(default)]
    pub taskbar_zoom: u8,
    pub height: i32,
    pub font_size: i32,
    pub gap: i32,
    pub interval_ms: u64,
    pub animation_ms: u32,
    pub hover_ms: Option<u32>,
    pub inbox_animation_ms: Option<u32>,
    pub widget_animation_ms: Option<u32>,
    #[serde(deserialize_with = "color")]
    pub background: u32,
    #[serde(deserialize_with = "color")]
    pub foreground: u32,
    #[serde(deserialize_with = "color")]
    pub accent: u32,
    pub left: Vec<Item>,
    pub right: Vec<Item>,
}
fn music_default() -> bool {
    true
}
fn color<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let s = String::deserialize(d)?;
    if s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit()) {
        return Ok(u32::from_str_radix(&s[1..], 16).unwrap().swap_bytes() >> 8);
    }
    Err(serde::de::Error::custom(crate::i18n::expected_rrggbb()))
}
pub const DEFAULT: &str = include_str!("default.toml");
pub fn path() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let local = exe.with_file_name("windbar.toml");
    if local.exists() {
        return local;
    }
    if let Some(dir) = exe.ancestors().nth(3) {
        if dir.join("Cargo.toml").is_file() && dir.join("windbar.toml").is_file() {
            return dir.join("windbar.toml");
        }
    }
    local
}
pub fn load() -> Result<Config, String> {
    match std::fs::read_to_string(path()) {
        Ok(s) => parse(s.trim_start_matches('\u{feff}')),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => parse(DEFAULT),
        Err(e) => Err(e.to_string()),
    }
}
pub fn parse(s: &str) -> Result<Config, String> {
    let c: Config = toml::from_str(s).map_err(|e| e.to_string())?;
    if !(24..=100).contains(&c.height)
        || !(10..=c.height.min(32) - 6).contains(&c.font_size)
        || !(4..=64).contains(&c.gap)
        || !(500..=60000).contains(&c.interval_ms)
        || c.animation_ms > 500
        || c.hover_ms.is_some_and(|ms| ms > 500)
        || c.widget_animation_ms.is_some_and(|ms| ms > 500)
        || c.inbox_animation_ms.is_some_and(|ms| ms > 500)
    {
        return Err(crate::i18n::invalid_dimensions().into());
    }
    if c.taskbar_transparency > 100 || c.taskbar_zoom > 40 {
        return Err(crate::i18n::invalid_taskbar().into());
    }
    if c.music_transparency > 60 {
        return Err(crate::i18n::invalid_opacity().into());
    }
    if c.date == Date::Hidden && c.time == Time::Hidden {
        return Err(crate::i18n::missing_clock_format().into());
    }
    let mut items = Vec::new();
    for i in c.left.iter().chain(&c.right) {
        if items.contains(i) {
            return Err(crate::i18n::duplicate_widget().into());
        }
        items.push(*i)
    }
    if items.is_empty() {
        return Err(crate::i18n::the_bar_is_empty().into());
    }
    Ok(c)
}
pub fn px(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + 48) / 96
}

#[test]
fn validate() {
    assert_eq!(parse(DEFAULT).unwrap().background, 0x161110);
    assert!(parse(&DEFAULT.replace("2000", "1")).is_err());
    assert!(parse(&DEFAULT.replace("taskbar_zoom = 0", "taskbar_zoom = 41")).is_err());
    assert!(
        parse(&DEFAULT.replace("taskbar_transparency = 0", "taskbar_transparency = 101")).is_err()
    );
    assert!(parse(&DEFAULT.replace("cpu", "ram")).is_err());
    assert!(parse(&DEFAULT.replace("#101116", "red")).is_err());
    assert_eq!([96, 120, 144, 192].map(|d| px(32, d)), [32, 40, 48, 64]);
}

pub fn hex(rgb: u32) -> String {
    format!("#{:06X}", rgb.swap_bytes() >> 8)
}

fn encode(current: &str, c: &Config) -> Result<String, String> {
    use toml_edit::{value, Array, DocumentMut};
    let mut doc = current
        .trim_start_matches('\u{feff}')
        .parse::<DocumentMut>()
        .map_err(|e| e.to_string())?;
    let items = |list: &[Item]| {
        list.iter()
            .map(|i| format!("{i:?}").to_lowercase())
            .collect::<Array>()
    };
    let mut set = |key: &str, mut v: toml_edit::Item| {
        if let Some(old) = doc.get(key).and_then(|i| i.as_value()) {
            if let Some(next) = v.as_value_mut() {
                *next.decor_mut() = old.decor().clone();
            }
        }
        doc[key] = v;
    };
    set("language", value(c.language.code()));
    set("date", value(format!("{:?}", c.date).to_lowercase()));
    set("time", value(format!("{:?}", c.time).to_lowercase()));
    set("weekday", value(c.weekday));
    set("music", value(c.music));
    set("music_transparency", value(c.music_transparency as i64));
    set("music_artist", value(c.music_artist));
    set("music_modes", value(c.music_modes));
    set("music_volume", value(c.music_volume));
    set("seconds", value(c.seconds));
    set(
        "load_bars",
        value(c.load_bars.into_iter().collect::<Array>()),
    );
    set(
        "temperatures",
        value(c.temperatures.into_iter().collect::<Array>()),
    );
    set("taskbar_transparency", value(c.taskbar_transparency as i64));
    set("taskbar_zoom", value(c.taskbar_zoom as i64));
    set("height", value(c.height as i64));
    set("font_size", value(c.font_size as i64));
    set("gap", value(c.gap as i64));
    set("interval_ms", value(c.interval_ms as i64));
    set("animation_ms", value(c.animation_ms as i64));
    if let Some(v) = c.hover_ms {
        set("hover_ms", value(v as i64))
    }
    if let Some(v) = c.widget_animation_ms {
        set("widget_animation_ms", value(v as i64))
    }
    set("background", value(hex(c.background)));
    set("foreground", value(hex(c.foreground)));
    set("accent", value(hex(c.accent)));
    set("left", value(items(&c.left)));
    set("right", value(items(&c.right)));
    if c.inbox_animation_ms.is_none() {
        doc.remove("inbox_animation_ms");
    }
    let result = doc.to_string();
    parse(&result)?;
    Ok(result)
}
pub fn save(c: &Config) -> Result<(), String> {
    let path = path();
    let current = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let text = encode(&current, c)?;
    let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
    let mut f = std::fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    use std::io::Write;
    let write = f.write_all(text.as_bytes()).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = write.and_then(|_| std::fs::rename(&tmp, &path)) {
        let _ = std::fs::remove_file(tmp);
        return Err(e.to_string());
    }
    Ok(())
}
#[test]
fn edit_roundtrip() {
    let mut c = parse(DEFAULT).unwrap();
    c.date = Date::Iso;
    c.time = Time::H12;
    c.seconds = true;
    c.weekday = true;
    c.load_bars = [true, true, false];
    c.temperatures = [false, true, false];
    c.height = 39;
    c.taskbar_transparency = 100;
    c.taskbar_zoom = 25;
    c.right.reverse();
    c.accent = 0x112233;
    let output = encode(DEFAULT, &c).unwrap();
    assert!(output.contains("#332211") && output.contains("# Логические"));
    assert_eq!(parse(&output).unwrap(), c);
    assert_eq!(parse(&encode("", &c).unwrap()).unwrap(), c);
    c.left.clear();
    c.right.clear();
    assert!(encode(DEFAULT, &c).is_err());
}

#[test]
fn language_roundtrip_and_legacy_profile() {
    use crate::i18n::Language::*;
    let old = DEFAULT.replace("language = \"auto\"", "");
    let mut c = parse(&old).unwrap();
    assert_eq!(c.language, Auto);
    for lang in [En, Ru, Auto] {
        c.language = lang;
        assert_eq!(parse(&encode(&old, &c).unwrap()).unwrap(), c);
    }
}
