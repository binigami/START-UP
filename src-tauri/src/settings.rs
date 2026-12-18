//! Step 5–7 files deserialize with Step 8 defaults; values use CSS/monitor-local units.
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

macro_rules! options {
    ($name:ident: $default:ident $(, $other:ident)*) => {
        #[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize,Default)]
        #[serde(rename_all="snake_case")] pub enum $name { #[default] $default, $($other),* }
    }
}
options!(ClickMode: Interactive,PassthroughHover,PassthroughLocked);
options!(Shape: Notch,Island);
options!(Placement: Center,Left,Right,Custom);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    #[default]
    #[serde(alias = "cat")] // Step 7: an unqualified sleeping cat becomes the default pet.
    Pet,
    Clock,
    Date,
    Dot,
    Stealth,
}
options!(PetType: Cat,Dog,Fox,Bunny,Bot);
options!(PetBehavior: Auto,Sleep,Walk,Sit,Eat);
options!(DockSkin: IconOrb,Pet,ChromaSphere,PulseRing,MinimalCore,Omnitrix,Pokeball);
options!(Corner: Balanced,Soft,Pill);
options!(Theme: Obsidian,Oled,Slate,Chroma,ChromaBlack,Rose,Lavender,Peach,Sakura,Candy,CustomSkin,LiveVideo);
options!(Accent: IceBlue,Cyan,Indigo,Emerald,Violet,Rose,Coral,Amber,Lime,Teal,Lavender,White);
options!(Speed: Normal,Relaxed,Quick);
options!(Profile: Fluid,Balanced,Battery);
options!(Reduce: System,Off,On);

fn bounded<'de, D: Deserializer<'de>, const LO: u32, const HI: u32>(d: D) -> Result<u32, D::Error> {
    let n = serde_json::Value::deserialize(d)?;
    if let Some(i) = n.as_i64() {
        Ok(i.clamp(LO as i64, HI as i64) as u32)
    } else if let Some(u) = n.as_u64() {
        Ok(u.clamp(LO as u64, HI as u64) as u32)
    } else {
        Err(serde::de::Error::custom("expected an integer"))
    }
}
macro_rules! bound {
    ($name:ident,$lo:literal,$hi:literal) => {
        fn $name<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
            bounded::<D, $lo, $hi>(d)
        }
    };
}
fn fraction<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0., 1.)))
}
bound!(read_bar_edge_margin_px, 0, 64);
bound!(read_island_top_offset_px, 0, 24);
bound!(read_resting_scale_pct, 80, 130);
bound!(read_open_scale_pct, 85, 130);
bound!(read_rim_intensity_pct, 0, 100);
bound!(read_hover_expand_delay_ms, 0, 2000);
bound!(read_auto_collapse_delay_ms, 0, 5000);
bound!(read_dock_orb_size_px, 44, 68);
bound!(read_dock_idle_opacity_pct, 40, 100);
bound!(read_dock_hover_scale_pct, 100, 115);
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub bar_enabled: bool,
    pub bar_shape: Shape,
    pub bar_monitor: String,
    pub bar_position: Placement,
    #[serde(deserialize_with = "read_bar_edge_margin_px")]
    pub bar_edge_margin_px: u32,
    #[serde(deserialize_with = "read_island_top_offset_px")]
    pub island_top_offset_px: u32,
    #[serde(deserialize_with = "fraction")]
    pub island_custom_x: Option<f64>,
    #[serde(deserialize_with = "fraction")]
    pub island_custom_y: Option<f64>,
    pub resting_content: Content,
    pub pet_type: PetType,
    pub pet_behavior: PetBehavior,
    #[serde(deserialize_with = "read_resting_scale_pct")]
    pub resting_scale_pct: u32,
    #[serde(deserialize_with = "read_open_scale_pct")]
    pub open_scale_pct: u32,
    pub corner_roundness: Corner,
    pub glass_theme: Theme,
    // User-facing origin; never opened from JSON. Playback reads only the imported snapshot.
    #[serde(deserialize_with = "optional_video_string")]
    pub live_video_path: Option<String>,
    #[serde(deserialize_with = "optional_video_string")]
    pub live_video_cache_key: Option<String>,
    pub accent_color: Accent,
    #[serde(deserialize_with = "read_rim_intensity_pct")]
    pub rim_intensity_pct: u32,
    pub collapsed_click_through: ClickMode,
    #[serde(deserialize_with = "read_hover_expand_delay_ms")]
    pub hover_expand_delay_ms: u32,
    #[serde(deserialize_with = "read_auto_collapse_delay_ms")]
    pub auto_collapse_delay_ms: u32,
    pub hidden_until_hover: bool,
    pub slim_on_maximized: bool,
    pub animation_speed: Speed,
    pub motion_profile: Profile,
    pub reduce_motion_mode: Reduce,
    pub dock_enabled: bool,
    pub dock_skin: DockSkin,
    pub dock_pet_follows_bar: bool,
    pub dock_pet_type: PetType,
    #[serde(deserialize_with = "read_dock_orb_size_px")]
    pub dock_orb_size_px: u32,
    #[serde(deserialize_with = "read_dock_idle_opacity_pct")]
    pub dock_idle_opacity_pct: u32,
    #[serde(deserialize_with = "read_dock_hover_scale_pct")]
    pub dock_hover_scale_pct: u32,
    pub dock_snap_edges: bool,
    pub dock_match_bar_theme: bool,
    pub dock_glass_theme: Theme,
    pub dock_accent_color: Accent,
    pub dock_idle_pulse: bool,
    #[serde(deserialize_with = "fraction")]
    pub dock_x: Option<f64>,
    #[serde(deserialize_with = "fraction")]
    pub dock_y: Option<f64>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            bar_enabled: true,
            bar_shape: Shape::Notch,
            bar_monitor: "primary".into(),
            bar_position: Placement::Center,
            bar_edge_margin_px: 16,
            island_top_offset_px: 10,
            island_custom_x: None,
            island_custom_y: None,
            resting_content: Content::Pet,
            pet_type: PetType::Cat,
            pet_behavior: PetBehavior::Auto,
            resting_scale_pct: 100,
            open_scale_pct: 100,
            corner_roundness: Corner::Balanced,
            glass_theme: Theme::Obsidian,
            live_video_path: None,
            live_video_cache_key: None,
            accent_color: Accent::IceBlue,
            rim_intensity_pct: 100,
            collapsed_click_through: ClickMode::Interactive,
            hover_expand_delay_ms: 0,
            auto_collapse_delay_ms: 350,
            hidden_until_hover: false,
            slim_on_maximized: false,
            animation_speed: Speed::Normal,
            motion_profile: Profile::Fluid,
            reduce_motion_mode: Reduce::System,
            dock_enabled: false,
            dock_skin: DockSkin::IconOrb,
            dock_pet_follows_bar: true,
            dock_pet_type: PetType::Cat,
            dock_orb_size_px: 54,
            dock_idle_opacity_pct: 88,
            dock_hover_scale_pct: 106,
            dock_snap_edges: true,
            dock_match_bar_theme: true,
            dock_glass_theme: Theme::Obsidian,
            dock_accent_color: Accent::Cyan,
            dock_idle_pulse: true,
            dock_x: None,
            dock_y: None,
        }
    }
}
fn optional_video_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    // A damaged optional media field should not erase unrelated Step 8 preferences.
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .map(str::to_owned))
}
impl Settings {
    pub fn normalize(mut self) -> Self {
        self.live_video_path = self
            .live_video_path
            .filter(|v| crate::media::valid_origin(v));
        self.live_video_cache_key = self
            .live_video_cache_key
            .filter(|v| self.live_video_path.is_some() && crate::media::valid_key(v));
        if self.bar_monitor.trim().is_empty() || self.bar_monitor.len() > 256 {
            self.bar_monitor = "primary".into();
        }
        if self.bar_shape == Shape::Notch && self.bar_position == Placement::Custom {
            self.bar_position = Placement::Center;
        }
        self
    }
    pub fn patch(&self, patch: serde_json::Value) -> Result<Self, String> {
        let mut v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let change = patch.as_object().ok_or("expected a settings object")?;
        let obj = v.as_object_mut().ok_or("settings serialization error")?;
        for (k, x) in change {
            if matches!(k.as_str(), "live_video_path" | "live_video_cache_key") {
                return Err("Use the local video picker to replace or clear a file.".into());
            }
            if !obj.contains_key(k) {
                return Err(format!("unknown preference: {k}"));
            }
            obj.insert(k.clone(), x.clone());
        }
        serde_json::from_value::<Self>(v)
            .map(Self::normalize)
            .map_err(|e| e.to_string())
    }
}
pub struct Store {
    pub path: PathBuf,
    pub current: Mutex<Settings>,
}
pub fn load(path: &Path) -> io::Result<Settings> {
    match fs::read(path) {
        Ok(data) => Ok(serde_json::from_slice::<Settings>(&data)
            .map(Settings::normalize)
            .unwrap_or_else(|e| {
                eprintln!("[notch] ignoring invalid settings: {e}");
                Settings::default()
            })),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e),
    }
}
pub fn persist(path: &Path, settings: Settings) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("missing config directory"))?;
    fs::create_dir_all(dir)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = loop {
        let tmp = dir.join(format!(
            ".notch-settings.{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        file.write_all(&serde_json::to_vec_pretty(&settings)?)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn default_json_is_the_step8_contract() {
        // Parse a JSON literal so this checks every externally visible key and value.
        let expected:serde_json::Value=serde_json::from_str(r#"{
          "bar_enabled":true,"bar_shape":"notch","bar_monitor":"primary","bar_position":"center",
          "bar_edge_margin_px":16,"island_top_offset_px":10,"island_custom_x":null,"island_custom_y":null,
          "pet_type":"cat","pet_behavior":"auto","dock_skin":"icon_orb","dock_pet_follows_bar":true,"dock_pet_type":"cat",
          "resting_content":"pet","resting_scale_pct":100,"open_scale_pct":100,"corner_roundness":"balanced",
          "glass_theme":"obsidian","live_video_path":null,"live_video_cache_key":null,"accent_color":"ice_blue","rim_intensity_pct":100,
          "collapsed_click_through":"interactive","hover_expand_delay_ms":0,"auto_collapse_delay_ms":350,
          "hidden_until_hover":false,"slim_on_maximized":false,"animation_speed":"normal",
          "motion_profile":"fluid","reduce_motion_mode":"system","dock_enabled":false,
          "dock_orb_size_px":54,"dock_idle_opacity_pct":88,"dock_hover_scale_pct":106,"dock_snap_edges":true,
          "dock_match_bar_theme":true,"dock_glass_theme":"obsidian","dock_accent_color":"cyan",
          "dock_idle_pulse":true,"dock_x":null,"dock_y":null}"#).unwrap();
        assert_eq!(serde_json::to_value(Settings::default()).unwrap(), expected);
    }
    #[test]
    fn legacy_migration_defaults() {
        let s: Settings = serde_json::from_value(
            json!({"collapsed_click_through":"passthrough_hover","hover_expand_delay_ms":444}),
        )
        .unwrap();
        assert_eq!(
            s,
            Settings {
                collapsed_click_through: ClickMode::PassthroughHover,
                hover_expand_delay_ms: 444,
                ..Settings::default()
            }
        );
        assert_eq!(Settings::default().dock_enabled, false);
        assert_eq!(Settings::default().bar_enabled, true);
    }
    #[test]
    fn step7_cat_migrates_without_discarding_nondefault_preferences() {
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        for k in [
            "pet_type",
            "pet_behavior",
            "dock_skin",
            "dock_pet_follows_bar",
            "dock_pet_type",
        ] {
            old.as_object_mut().unwrap().remove(k);
        }
        old["resting_content"] = json!("cat");
        old["glass_theme"] = json!("obsidian");
        old["accent_color"] = json!("ice_blue");
        old["bar_shape"] = json!("island");
        old["hover_expand_delay_ms"] = json!(420);
        old["dock_enabled"] = json!(true);
        let s: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(
            s,
            Settings {
                bar_shape: Shape::Island,
                hover_expand_delay_ms: 420,
                dock_enabled: true,
                ..Settings::default()
            }
        );
        assert_eq!(serde_json::to_value(s).unwrap()["resting_content"], "pet");
    }
    #[test]
    fn new_options_round_trip_through_validated_live_patches() {
        let defaults = Settings::default();
        let assert_enum = |key: &str, values: &[&str]| {
            for value in values {
                let changed = defaults.patch(json!({(key): value})).unwrap();
                let encoded = serde_json::to_value(&changed).unwrap();
                assert_eq!(encoded[key], *value);
                assert_eq!(
                    serde_json::from_value::<Settings>(encoded).unwrap(),
                    changed
                );
            }
            assert!(defaults.patch(json!({(key): "not_a_mode"})).is_err());
        };
        for k in ["glass_theme", "dock_glass_theme"] {
            assert_enum(
                k,
                &[
                    "obsidian",
                    "oled",
                    "slate",
                    "chroma",
                    "chroma_black",
                    "rose",
                    "lavender",
                    "peach",
                    "sakura",
                    "candy",
                ],
            );
        }
        for k in ["accent_color", "dock_accent_color"] {
            assert_enum(
                k,
                &[
                    "ice_blue", "cyan", "indigo", "emerald", "violet", "rose", "coral", "amber",
                    "lime", "teal", "lavender", "white",
                ],
            );
        }
        for k in ["pet_type", "dock_pet_type"] {
            assert_enum(k, &["cat", "dog", "fox", "bunny", "bot"]);
        }
        assert_enum(
            "resting_content",
            &["pet", "clock", "date", "dot", "stealth"],
        );
        assert_enum("pet_behavior", &["auto", "sleep", "walk", "sit", "eat"]);
        assert_enum(
            "dock_skin",
            &[
                "icon_orb",
                "pet",
                "chroma_sphere",
                "pulse_ring",
                "minimal_core",
            ],
        );
        assert!(
            !defaults
                .patch(json!({"dock_pet_follows_bar":false}))
                .unwrap()
                .dock_pet_follows_bar
        );
    }
    #[test]
    fn all_numeric_ranges() {
        fn check(k: &str, lo: u32, hi: u32) {
            let s = Settings::default();
            for (v, want) in [(json!(-400), lo), (json!(u64::MAX), hi)] {
                assert_eq!(
                    serde_json::to_value(s.patch(json!({(k):v})).unwrap()).unwrap()[k],
                    want
                );
            }
            assert!(s.patch(json!({(k):"abc"})).is_err());
        }
        check("bar_edge_margin_px", 0, 64);
        check("island_top_offset_px", 0, 24);
        check("resting_scale_pct", 80, 130);
        check("open_scale_pct", 85, 130);
        check("rim_intensity_pct", 0, 100);
        check("hover_expand_delay_ms", 0, 2000);
        check("auto_collapse_delay_ms", 0, 5000);
        check("dock_orb_size_px", 44, 68);
        check("dock_idle_opacity_pct", 40, 100);
        check("dock_hover_scale_pct", 100, 115);
    }
    #[test]
    fn shells_independent_and_mutually_exclusive() {
        for b in [false, true] {
            for d in [false, true] {
                let v = Settings::default()
                    .patch(json!({"bar_enabled":b,"dock_enabled":d}))
                    .unwrap();
                assert_eq!((v.bar_enabled, v.dock_enabled), (b, d));
            }
        }
        let custom=Settings::default().patch(json!({"bar_shape":"island","bar_position":"custom","island_custom_x":-1.0,"island_custom_y":1.75})).unwrap();
        assert_eq!(
            (custom.island_custom_x, custom.island_custom_y),
            (Some(0.), Some(1.))
        );
        assert_eq!(
            custom
                .patch(json!({"bar_shape":"notch"}))
                .unwrap()
                .bar_position,
            Placement::Center
        );
        assert!(custom.patch(json!({"bar_shape":"both"})).is_err());
        assert!(custom.patch(json!({"bogus":1})).is_err());
    }
    #[test]
    fn missing_corrupt_and_replacement() {
        let dir = std::env::temp_dir().join(format!(
            "startup-config-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("settings.json");
        assert_eq!(load(&path).unwrap(), Settings::default());
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, b"broken").unwrap();
        assert_eq!(load(&path).unwrap(), Settings::default());
        let saved = Settings {
            hover_expand_delay_ms: 724,
            collapsed_click_through: ClickMode::PassthroughHover,
            ..Settings::default()
        };
        persist(&path, saved.clone()).unwrap();
        assert_eq!(saved, load(&path).unwrap());
        persist(&path, Settings::default()).unwrap();
        assert_eq!(load(&path).unwrap(), Settings::default());
        fs::remove_dir_all(dir).unwrap();
    }
}
