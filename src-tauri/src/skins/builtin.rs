//! Built-in showcase packs: Default Obsidian Studio + 3 original fandom-inspired packs.
use super::manifest::{
    DockSkinConfig, NotchSkinConfig, SettingsSkinConfig, SkinManifest, SkinTokens,
    WallpaperSkinConfig, SUPPORTED_SCHEMA,
};

pub const BUILTIN_IDS: &[&str] = &["default", "apex-gt", "solar-ki", "chrono-core"];

pub fn is_builtin(id: &str) -> bool {
    BUILTIN_IDS.contains(&id)
}

pub fn builtin_manifests() -> Vec<SkinManifest> {
    vec![
        SkinManifest {
            schema: SUPPORTED_SCHEMA,
            id: "default".into(),
            name: "Obsidian Studio".into(),
            author: "Start Up Studio".into(),
            version: "1.0.0".into(),
            category: "Studio".into(),
            description: "Signature dark living glass with the original sleeping cat mascot.".into(),
            surfaces: vec![
                "notch".into(),
                "dock".into(),
                "settings".into(),
                "wallpaper".into(),
            ],
            tokens: SkinTokens {
                accent: "#96afff".into(),
                accent_soft: "rgba(150, 175, 255, 0.20)".into(),
                surface_bg: "#0b0d14".into(),
                surface_border: "rgba(255, 255, 255, 0.14)".into(),
                glow: "rgba(150, 175, 255, 0.36)".into(),
                radius_scale: 1.0,
            },
            notch: Some(NotchSkinConfig {
                mascot_asset: None,
                mascot_kind: None,
                backdrop_asset: None,
                label: Some("Sleeping Cat".into()),
                builtin_mascot: None,
            }),
            dock: Some(DockSkinConfig {
                wheel_style: Some("studio-glass".into()),
                rim_accent: Some("#96afff".into()),
                center_asset: None,
                backdrop_asset: None,
                builtin_emblem: None,
            }),
            settings: Some(SettingsSkinConfig {
                backdrop_asset: None,
                card_tint: Some("rgba(150, 175, 255, 0.06)".into()),
                backdrop_style: Some("obsidian-studio".into()),
            }),
            wallpaper: Some(WallpaperSkinConfig {
                media_asset: None,
                media_kind: Some("css".into()),
                builtin_preset: Some("default".into()),
                fit: Some("cover".into()),
                label: Some("Obsidian Horizon".into()),
            }),
            widgets: None,
            taskbar: None,
        },
        SkinManifest {
            schema: SUPPORTED_SCHEMA,
            id: "apex-gt".into(),
            name: "Apex GT".into(),
            author: "Start Up Studio".into(),
            version: "1.0.0".into(),
            category: "Motorsport".into(),
            description: "Carbon-crimson tachometer notch, alloy-spoke caliper wheel, and dark cockpit glass.".into(),
            surfaces: vec![
                "notch".into(),
                "dock".into(),
                "settings".into(),
                "wallpaper".into(),
            ],
            tokens: SkinTokens {
                accent: "#ff3b4e".into(),
                accent_soft: "rgba(255, 59, 78, 0.22)".into(),
                surface_bg: "#121015".into(),
                surface_border: "rgba(255, 72, 92, 0.36)".into(),
                glow: "rgba(255, 59, 78, 0.48)".into(),
                radius_scale: 0.92,
            },
            notch: Some(NotchSkinConfig {
                mascot_asset: None,
                mascot_kind: None,
                backdrop_asset: None,
                label: Some("RPM Tachometer".into()),
                builtin_mascot: Some("apex-gt".into()),
            }),
            dock: Some(DockSkinConfig {
                wheel_style: Some("alloy-caliper".into()),
                rim_accent: Some("#ff3b4e".into()),
                center_asset: None,
                backdrop_asset: None,
                builtin_emblem: Some("apex-gt".into()),
            }),
            settings: Some(SettingsSkinConfig {
                backdrop_asset: None,
                card_tint: Some("rgba(255, 59, 78, 0.08)".into()),
                backdrop_style: Some("carbon-cockpit".into()),
            }),
            wallpaper: Some(WallpaperSkinConfig {
                media_asset: None,
                media_kind: Some("css".into()),
                builtin_preset: Some("apex-gt".into()),
                fit: Some("cover".into()),
                label: Some("Carbon Horizon Grid".into()),
            }),
            widgets: None,
            taskbar: None,
        },
        SkinManifest {
            schema: SUPPORTED_SCHEMA,
            id: "solar-ki".into(),
            name: "Solar Ki".into(),
            author: "Start Up Studio".into(),
            version: "1.0.0".into(),
            category: "Anime Energy".into(),
            description: "Radiant amber-gold Ki energy orb, luminous star-core radial wheel, and twilight aura.".into(),
            surfaces: vec![
                "notch".into(),
                "dock".into(),
                "settings".into(),
                "wallpaper".into(),
            ],
            tokens: SkinTokens {
                accent: "#ffb326".into(),
                accent_soft: "rgba(255, 179, 38, 0.24)".into(),
                surface_bg: "#131022".into(),
                surface_border: "rgba(255, 190, 64, 0.38)".into(),
                glow: "rgba(255, 146, 24, 0.52)".into(),
                radius_scale: 1.05,
            },
            notch: Some(NotchSkinConfig {
                mascot_asset: None,
                mascot_kind: None,
                backdrop_asset: None,
                label: Some("Ki Energy Orb".into()),
                builtin_mascot: Some("solar-ki".into()),
            }),
            dock: Some(DockSkinConfig {
                wheel_style: Some("star-core".into()),
                rim_accent: Some("#ffb326".into()),
                center_asset: None,
                backdrop_asset: None,
                builtin_emblem: Some("solar-ki".into()),
            }),
            settings: Some(SettingsSkinConfig {
                backdrop_asset: None,
                card_tint: Some("rgba(255, 179, 38, 0.09)".into()),
                backdrop_style: Some("twilight-aura".into()),
            }),
            wallpaper: Some(WallpaperSkinConfig {
                media_asset: None,
                media_kind: Some("css".into()),
                builtin_preset: Some("solar-ki".into()),
                fit: Some("cover".into()),
                label: Some("Twilight Ki Aura".into()),
            }),
            widgets: None,
            taskbar: None,
        },
        SkinManifest {
            schema: SUPPORTED_SCHEMA,
            id: "chrono-core".into(),
            name: "Chrono Core".into(),
            author: "Start Up Studio".into(),
            version: "1.0.0".into(),
            category: "Sci-Fi Dial".into(),
            description: "Emerald-core reactor emblem, sci-fi chronometer radial dial, and laboratory glass.".into(),
            surfaces: vec![
                "notch".into(),
                "dock".into(),
                "settings".into(),
                "wallpaper".into(),
            ],
            tokens: SkinTokens {
                accent: "#3df58a".into(),
                accent_soft: "rgba(61, 245, 138, 0.22)".into(),
                surface_bg: "#08140e".into(),
                surface_border: "rgba(74, 248, 148, 0.36)".into(),
                glow: "rgba(61, 245, 138, 0.48)".into(),
                radius_scale: 1.0,
            },
            notch: Some(NotchSkinConfig {
                mascot_asset: None,
                mascot_kind: None,
                backdrop_asset: None,
                label: Some("Reactor Core".into()),
                builtin_mascot: Some("chrono-core".into()),
            }),
            dock: Some(DockSkinConfig {
                wheel_style: Some("chrono-dial".into()),
                rim_accent: Some("#3df58a".into()),
                center_asset: None,
                backdrop_asset: None,
                builtin_emblem: Some("chrono-core".into()),
            }),
            settings: Some(SettingsSkinConfig {
                backdrop_asset: None,
                card_tint: Some("rgba(61, 245, 138, 0.08)".into()),
                backdrop_style: Some("emerald-lab".into()),
            }),
            wallpaper: Some(WallpaperSkinConfig {
                media_asset: None,
                media_kind: Some("css".into()),
                builtin_preset: Some("chrono-core".into()),
                fit: Some("cover".into()),
                label: Some("Emerald Reactor Grid".into()),
            }),
            widgets: None,
            taskbar: None,
        },
    ]
}

pub fn find_builtin(id: &str) -> Option<SkinManifest> {
    builtin_manifests().into_iter().find(|m| m.id == id)
}
