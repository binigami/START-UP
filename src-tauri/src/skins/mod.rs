//! Modular mix-and-match `.startskin` Skin Engine, store, and Tauri IPC commands.
pub mod archive;
pub mod builtin;
pub mod manifest;
pub mod pack_gen;

use crate::{
    platform::dialog,
    preferences::{self, settings_only},
    settings::{self, SkinSlots},
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use manifest::{
    DockSkinConfig, NotchSkinConfig, SettingsSkinConfig, SkinManifest, SkinTokens,
    TaskbarSkinConfig, WallpaperSkinConfig, WidgetsSkinConfig,
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

pub type SkinAssetBytes = (String, Vec<u8>);
pub type ComposedSkinPack = (SkinManifest, Vec<SkinAssetBytes>);

pub struct SkinStore {
    pub root: PathBuf,
}

impl SkinStore {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            root: app_data_dir.join("skins"),
        }
    }

    pub fn list_all(&self) -> Vec<SkinSummary> {
        let mut out: Vec<SkinSummary> = builtin::builtin_manifests()
            .into_iter()
            .map(|m| SkinSummary::from_manifest(m, true))
            .collect();

        if let Ok(entries) = fs::read_dir(&self.root) {
            let mut user_packs = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(dir_name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if dir_name.starts_with('.') || builtin::is_builtin(dir_name) {
                    continue;
                }
                let manifest_path = path.join("manifest.json");
                let Ok(bytes) = bounded_read(&manifest_path) else {
                    continue;
                };
                if let Ok(m) = manifest::parse_and_validate(&bytes, false) {
                    if m.id == dir_name {
                        user_packs.push(SkinSummary::from_manifest(m, false));
                    }
                }
            }
            user_packs.sort_by_key(|a| a.name.to_lowercase());
            out.extend(user_packs);
        }
        out
    }

    pub fn find(&self, id: &str) -> Option<(SkinManifest, bool, Option<PathBuf>)> {
        if let Some(m) = builtin::find_builtin(id) {
            return Some((m, true, None));
        }
        manifest::validate_skin_id(id).ok()?;
        let dir = self.root.join(id);
        let bytes = bounded_read(dir.join("manifest.json")).ok()?;
        let m = manifest::parse_and_validate(&bytes, false).ok()?;
        if m.id != id {
            return None;
        }
        Some((m, false, Some(dir)))
    }

    pub fn delete_user_skin(&self, id: &str) -> Result<(), String> {
        if builtin::is_builtin(id) {
            return Err(format!("Built-in skin '{id}' cannot be deleted."));
        }
        manifest::validate_skin_id(id)?;
        let dir = self.root.join(id);
        if !dir.exists() {
            return Err(format!("Skin '{id}' is not installed."));
        }
        fs::remove_dir_all(&dir).map_err(|e| format!("Failed deleting skin '{id}': {e}"))
    }

    pub fn resolve_surface(&self, surface: &str, slots: &SkinSlots) -> ResolvedSurfaceSkin {
        let requested_id = slots.get(surface).unwrap_or("default");
        let (manifest, is_builtin, dir) = self
            .find(requested_id)
            .filter(|(m, _, _)| surface == "taskbar" || m.surfaces.iter().any(|s| s == surface))
            .unwrap_or_else(|| {
                (
                    builtin::find_builtin("default").expect("default skin"),
                    true,
                    None,
                )
            });

        let mut resolved = ResolvedSurfaceSkin {
            surface: surface.to_string(),
            skin_id: manifest.id.clone(),
            name: manifest.name.clone(),
            builtin: is_builtin,
            tokens: manifest.tokens.clone(),
            mascot_kind: None,
            mascot_data_url: None,
            mascot_lottie: None,
            builtin_mascot: None,
            backdrop_data_url: None,
            label: None,
            wheel_style: None,
            rim_accent: None,
            center_data_url: None,
            builtin_emblem: None,
            card_tint: None,
            backdrop_style: None,
            wallpaper_preset: None,
            wallpaper_kind: None,
            wallpaper_media_path: None,
            wallpaper_data_url: None,
            wallpaper_fit: None,
            widgets_card_bg: None,
            widgets_card_border: None,
            widgets_accent: None,
            widgets_glow: None,
            widgets_clock_style: None,
            widgets_radius_scale: None,
            taskbar_tint_hex: None,
            taskbar_rim_accent: None,
            taskbar_glow: None,
            taskbar_drawer_bg: None,
            taskbar_drawer_border: None,
            taskbar_recommended_style: None,
            taskbar_opacity: None,
        };

        match surface {
            "notch" => {
                if let Some(n) = &manifest.notch {
                    resolved.mascot_kind = n.mascot_kind.clone();
                    resolved.builtin_mascot = n.builtin_mascot.clone();
                    resolved.label = n.label.clone();
                    if let (Some(base), Some(asset)) = (&dir, &n.mascot_asset) {
                        if n.mascot_kind.as_deref() == Some("lottie")
                            || asset.to_ascii_lowercase().ends_with(".json")
                        {
                            resolved.mascot_kind = Some("lottie".into());
                            resolved.mascot_lottie = read_safe_json_asset(base, asset);
                        } else {
                            resolved.mascot_kind = Some("image".into());
                            resolved.mascot_data_url = read_safe_image_data_url(base, asset);
                        }
                    }
                    if let (Some(base), Some(asset)) = (&dir, &n.backdrop_asset) {
                        resolved.backdrop_data_url = read_safe_image_data_url(base, asset);
                    }
                }
            }
            "dock" => {
                if let Some(d) = &manifest.dock {
                    resolved.wheel_style = d.wheel_style.clone();
                    resolved.rim_accent = d.rim_accent.clone();
                    resolved.builtin_emblem = d.builtin_emblem.clone();
                    if let (Some(base), Some(asset)) = (&dir, &d.center_asset) {
                        resolved.center_data_url = read_safe_image_data_url(base, asset);
                    }
                    if let (Some(base), Some(asset)) = (&dir, &d.backdrop_asset) {
                        resolved.backdrop_data_url = read_safe_image_data_url(base, asset);
                    }
                }
            }
            "settings" => {
                if let Some(s) = &manifest.settings {
                    resolved.card_tint = s.card_tint.clone();
                    resolved.backdrop_style = s.backdrop_style.clone();
                    if let (Some(base), Some(asset)) = (&dir, &s.backdrop_asset) {
                        resolved.backdrop_data_url = read_safe_image_data_url(base, asset);
                    }
                }
            }
            "wallpaper" => {
                if let Some(w) = &manifest.wallpaper {
                    resolved.wallpaper_preset = w.builtin_preset.clone();
                    resolved.wallpaper_kind = w.media_kind.clone();
                    resolved.wallpaper_fit = w.fit.clone();
                    resolved.label = w.label.clone();
                    if let (Some(base), Some(asset)) = (&dir, &w.media_asset) {
                        let lower = asset.to_ascii_lowercase();
                        if lower.ends_with(".mp4") || lower.ends_with(".webm") {
                            if let Ok(clean) = manifest::validate_asset_path("wallpaper.media_asset", asset) {
                                let full = base.join(&clean);
                                if full.is_file() {
                                    resolved.wallpaper_kind = Some("video".into());
                                    resolved.wallpaper_media_path = Some(full.to_string_lossy().into_owned());
                                }
                            }
                        } else if let Some(url) = read_safe_image_data_url(base, asset) {
                            resolved.wallpaper_kind = Some("image".into());
                            resolved.wallpaper_data_url = Some(url);
                        }
                    }
                }
            }
            "widgets" => {
                if let Some(wg) = &manifest.widgets {
                    resolved.widgets_card_bg = wg.card_bg.clone();
                    resolved.widgets_card_border = wg.card_border.clone();
                    resolved.widgets_accent = wg.accent.clone();
                    resolved.widgets_glow = wg.glow.clone();
                    resolved.widgets_clock_style = wg.clock_style.clone();
                    resolved.widgets_radius_scale = wg.radius_scale;
                }
            }
            "taskbar" => {
                if let Some(tb) = &manifest.taskbar {
                    resolved.taskbar_tint_hex = tb.tint_hex.clone();
                    resolved.taskbar_rim_accent = tb.rim_accent.clone();
                    resolved.taskbar_glow = tb.glow.clone();
                    resolved.taskbar_drawer_bg = tb.drawer_bg.clone();
                    resolved.taskbar_drawer_border = tb.drawer_border.clone();
                    resolved.taskbar_recommended_style = tb.recommended_style.clone();
                    resolved.taskbar_opacity = tb.opacity;
                }
            }
            _ => {}
        }

        resolved
    }

    /// Exports any installed built-in or user skin pack to `output_zip`,
    /// running strict `validate_archive` self-check before atomic finalization.
    pub fn export_pack_to(
        &self,
        skin_id: &str,
        output_zip: &Path,
    ) -> Result<ExportedSkinResult, String> {
        let (manifest, _, dir) = self
            .find(skin_id)
            .ok_or_else(|| format!("Skin pack '{skin_id}' is not installed."))?;
        let validated = archive::export_installed_pack(&manifest, dir.as_deref(), output_zip)?;
        let bytes = fs::metadata(output_zip).map(|m| m.len()).unwrap_or(0);
        let filename = output_zip
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("pack.startskin")
            .to_string();
        Ok(ExportedSkinResult {
            path: output_zip.to_string_lossy().into_owned(),
            filename,
            id: validated.id,
            name: validated.name,
            bytes,
        })
    }

    /// Composes the user's current 6-surface Mix & Match loadout into a standalone
    /// schema-v1 `SkinManifest` + collision-free asset table.
    pub fn compose_mix_pack(
        &self,
        slots: &SkinSlots,
        raw_name: &str,
        raw_author: &str,
    ) -> Result<ComposedSkinPack, String> {
        let name = sanitize_mix_text("name", raw_name, 64, false)?;
        let author = sanitize_mix_text("author", raw_author, 64, true)?;
        let id = derive_mix_skin_id(&name);

        let default_pack = || {
            (
                builtin::find_builtin("default").expect("default skin"),
                true,
                None,
            )
        };
        let load_slot = |surface: &str| {
            let sid = slots.get(surface).unwrap_or("default");
            self.find(sid)
                .filter(|(m, _, _)| surface == "taskbar" || m.surfaces.iter().any(|s| s == surface))
                .unwrap_or_else(default_pack)
        };

        let (notch_m, _, notch_dir) = load_slot("notch");
        let (dock_m, _, dock_dir) = load_slot("dock");
        let (settings_m, _, settings_dir) = load_slot("settings");
        let (wallpaper_m, _, wallpaper_dir) = load_slot("wallpaper");
        let (widgets_m, _, _) = load_slot("widgets");
        let (taskbar_m, _, _) = load_slot("taskbar");

        // Primary palette tokens come from Settings if customized, else first customized surface.
        let primary_tokens = if settings_m.id != "default" {
            settings_m.tokens.clone()
        } else if notch_m.id != "default" {
            notch_m.tokens.clone()
        } else if dock_m.id != "default" {
            dock_m.tokens.clone()
        } else if wallpaper_m.id != "default" {
            wallpaper_m.tokens.clone()
        } else if widgets_m.id != "default" {
            widgets_m.tokens.clone()
        } else if taskbar_m.id != "default" {
            taskbar_m.tokens.clone()
        } else {
            settings_m.tokens.clone()
        };

        let mut used_assets: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut merged_assets: Vec<(String, Vec<u8>)> = Vec::new();

        let mut import_asset = |surface: &str,
                                dir: Option<&Path>,
                                asset_opt: &mut Option<String>|
         -> Result<(), String> {
            let Some(rel) = asset_opt.clone() else {
                return Ok(());
            };
            let Some(base) = dir else {
                *asset_opt = None;
                return Ok(());
            };
            let clean = manifest::validate_asset_path("asset", &rel)?;
            let data = bounded_read(base.join(&clean))
                .map_err(|e| format!("Read {surface} asset '{clean}': {e}"))?;
            let orig_name = clean.strip_prefix("assets/").unwrap_or("asset.bin");
            let mut candidate = format!("assets/{surface}-{orig_name}");
            let mut n = 1usize;
            while used_assets.contains(&candidate.to_ascii_lowercase()) || candidate.len() > 120 {
                let (stem, ext) = orig_name.rsplit_once('.').unwrap_or((orig_name, "bin"));
                let short_stem: String = stem.chars().take(32).collect();
                candidate = format!("assets/{surface}-{n}-{short_stem}.{ext}");
                n += 1;
            }
            let checked = manifest::validate_asset_path("asset", &candidate)?;
            used_assets.insert(checked.to_ascii_lowercase());
            merged_assets.push((checked.clone(), data));
            *asset_opt = Some(checked);
            Ok(())
        };

        let mut notch_cfg = notch_m.notch.clone().unwrap_or_default();
        notch_cfg.builtin_mascot = None;
        import_asset("notch", notch_dir.as_deref(), &mut notch_cfg.mascot_asset)?;
        import_asset("notch", notch_dir.as_deref(), &mut notch_cfg.backdrop_asset)?;

        let mut dock_cfg = dock_m.dock.clone().unwrap_or_default();
        dock_cfg.builtin_emblem = None;
        import_asset("dock", dock_dir.as_deref(), &mut dock_cfg.center_asset)?;
        import_asset("dock", dock_dir.as_deref(), &mut dock_cfg.backdrop_asset)?;

        let mut settings_cfg = settings_m.settings.clone().unwrap_or_default();
        import_asset(
            "settings",
            settings_dir.as_deref(),
            &mut settings_cfg.backdrop_asset,
        )?;

        let mut wallpaper_cfg = wallpaper_m.wallpaper.clone().unwrap_or_default();
        wallpaper_cfg.builtin_preset = None;
        import_asset(
            "wallpaper",
            wallpaper_dir.as_deref(),
            &mut wallpaper_cfg.media_asset,
        )?;

        let widgets_cfg = widgets_m.widgets.clone().unwrap_or_default();
        let taskbar_cfg = taskbar_m.taskbar.clone().unwrap_or_default();

        let mut desc = format!(
            "Mixed 6-surface pack: Notch ({}), Dock ({}), Settings ({}), Wallpaper ({}), Widgets ({}), Taskbar ({}).",
            notch_m.name,
            dock_m.name,
            settings_m.name,
            wallpaper_m.name,
            widgets_m.name,
            taskbar_m.name
        );
        if desc.len() > 240 {
            desc.truncate(237);
            desc.push_str("...");
        }

        let manifest = SkinManifest {
            schema: manifest::SUPPORTED_SCHEMA,
            id,
            name,
            author,
            version: "1.0.0".into(),
            category: "Custom Mix".into(),
            description: desc,
            surfaces: vec![
                "notch".into(),
                "dock".into(),
                "settings".into(),
                "wallpaper".into(),
                "widgets".into(),
                "taskbar".into(),
            ],
            tokens: primary_tokens,
            notch: Some(notch_cfg),
            dock: Some(dock_cfg),
            settings: Some(settings_cfg),
            wallpaper: Some(wallpaper_cfg),
            widgets: Some(widgets_cfg),
            taskbar: Some(taskbar_cfg),
        };

        Ok((manifest, merged_assets))
    }

    /// Exports the user's current 6-surface Mix & Match loadout to `output_zip`.
    pub fn export_mix_to(
        &self,
        slots: &SkinSlots,
        name: &str,
        author: &str,
        output_zip: &Path,
    ) -> Result<ExportedSkinResult, String> {
        let (manifest, assets) = self.compose_mix_pack(slots, name, author)?;
        let validated = archive::write_and_validate_archive(&manifest, &assets, output_zip)?;
        let bytes = fs::metadata(output_zip).map(|m| m.len()).unwrap_or(0);
        let filename = output_zip
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("mix.startskin")
            .to_string();
        Ok(ExportedSkinResult {
            path: output_zip.to_string_lossy().into_owned(),
            filename,
            id: validated.id,
            name: validated.name,
            bytes,
        })
    }
}

fn sanitize_mix_text(
    field: &str,
    raw: &str,
    max_len: usize,
    allow_default_author: bool,
) -> Result<String, String> {
    let cleaned: String = raw
        .replace("..", " ")
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
        .collect();
    let collapsed: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        if allow_default_author {
            return Ok("Start Up Creator".into());
        }
        return Err(format!("Pack {field} cannot be empty."));
    }
    let truncated: String = collapsed.chars().take(max_len).collect();
    let final_val = truncated.trim().to_string();
    if final_val.is_empty() {
        if allow_default_author {
            return Ok("Start Up Creator".into());
        }
        return Err(format!("Pack {field} cannot be empty."));
    }
    Ok(final_val)
}

pub fn derive_mix_skin_id(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() {
            slug.push((b as char).to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty()
        || !slug
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        slug = format!("mix-{slug}");
        while slug.ends_with('-') {
            slug.pop();
        }
        if slug == "mix" {
            slug = "mix-pack".into();
        }
    }
    if slug.len() > 42 {
        slug.truncate(42);
        while slug.ends_with('-') {
            slug.pop();
        }
    }
    if builtin::is_builtin(&slug) || matches!(slug.as_str(), "con" | "prn" | "aux" | "nul") {
        slug = format!("mix-{slug}");
    }
    if slug.len() > 48 {
        slug.truncate(48);
    }
    slug
}

fn bounded_read(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    let cap = if archive::is_video_asset(&path.as_ref().to_string_lossy()) {
        archive::MAX_VIDEO_ASSET_BYTES
    } else {
        archive::MAX_ASSET_BYTES
    };
    fs::File::open(path)?
        .take(cap + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > cap {
        return Err(std::io::Error::other("Asset too large"));
    }
    Ok(bytes)
}
fn read_safe_image_data_url(base: &Path, rel: &str) -> Option<String> {
    let clean = manifest::validate_asset_path("asset", rel).ok()?;
    let bytes = bounded_read(base.join(&clean)).ok()?;
    archive::verify_raster_magic(&clean, &bytes).ok()?;
    let mime = match clean
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())?
        .as_str()
    {
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", B64.encode(&bytes)))
}

fn read_safe_json_asset(base: &Path, rel: &str) -> Option<serde_json::Value> {
    let clean = manifest::validate_asset_path("asset", rel).ok()?;
    let bytes = bounded_read(base.join(&clean)).ok()?;
    archive::verify_lottie_json(&clean, &bytes).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportedSkinResult {
    pub path: String,
    pub filename: String,
    pub id: String,
    pub name: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkinSummary {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub description: String,
    pub surfaces: Vec<String>,
    pub builtin: bool,
    pub tokens: SkinTokens,
    pub notch: Option<NotchSkinConfig>,
    pub dock: Option<DockSkinConfig>,
    pub settings: Option<SettingsSkinConfig>,
    pub wallpaper: Option<WallpaperSkinConfig>,
    pub widgets: Option<WidgetsSkinConfig>,
    pub taskbar: Option<TaskbarSkinConfig>,
}

impl SkinSummary {
    fn from_manifest(m: SkinManifest, builtin: bool) -> Self {
        Self {
            id: m.id,
            name: m.name,
            author: m.author,
            version: m.version,
            category: m.category,
            description: m.description,
            surfaces: m.surfaces,
            builtin,
            tokens: m.tokens,
            notch: m.notch,
            dock: m.dock,
            settings: m.settings,
            wallpaper: m.wallpaper,
            widgets: m.widgets,
            taskbar: m.taskbar,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedSurfaceSkin {
    pub surface: String,
    pub skin_id: String,
    pub name: String,
    pub builtin: bool,
    pub tokens: SkinTokens,
    pub mascot_kind: Option<String>,
    pub mascot_data_url: Option<String>,
    pub mascot_lottie: Option<serde_json::Value>,
    pub builtin_mascot: Option<String>,
    pub backdrop_data_url: Option<String>,
    pub label: Option<String>,
    pub wheel_style: Option<String>,
    pub rim_accent: Option<String>,
    pub center_data_url: Option<String>,
    pub builtin_emblem: Option<String>,
    pub card_tint: Option<String>,
    pub backdrop_style: Option<String>,
    pub wallpaper_preset: Option<String>,
    pub wallpaper_kind: Option<String>,
    pub wallpaper_media_path: Option<String>,
    pub wallpaper_data_url: Option<String>,
    pub wallpaper_fit: Option<String>,
    pub widgets_card_bg: Option<String>,
    pub widgets_card_border: Option<String>,
    pub widgets_accent: Option<String>,
    pub widgets_glow: Option<String>,
    pub widgets_clock_style: Option<String>,
    pub widgets_radius_scale: Option<f64>,
    pub taskbar_tint_hex: Option<String>,
    pub taskbar_rim_accent: Option<String>,
    pub taskbar_glow: Option<String>,
    pub taskbar_drawer_bg: Option<String>,
    pub taskbar_drawer_border: Option<String>,
    pub taskbar_recommended_style: Option<String>,
    pub taskbar_opacity: Option<f32>,
}

fn shell_or_settings(win: &WebviewWindow) -> Result<(), String> {
    if matches!(
        win.label(),
        "notch" | "dock" | "settings" | "wallpaper" | "widgets"
    ) {
        Ok(())
    } else {
        Err("local shell or settings window required".into())
    }
}

fn emit_skins_updated(app: &AppHandle, slots: &SkinSlots) {
    let _ = app.emit("skins:updated", slots);
}

#[tauri::command]
pub fn skins_list(
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
) -> Result<Vec<SkinSummary>, String> {
    shell_or_settings(&window)?;
    Ok(store.list_all())
}

#[tauri::command]
pub fn skins_import_pick(
    app: AppHandle,
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
) -> Result<Option<SkinSummary>, String> {
    settings_only(&window)?;
    let chosen = preferences::on_main(&app, move |a| {
        let win = a
            .get_webview_window("settings")
            .ok_or_else(|| "Settings window unavailable.".to_string())?;
        dialog::pick_startskin(&win)
    })?;
    let Some(path) = chosen else {
        return Ok(None);
    };
    let installed = archive::validate_and_install(&path, &store.root)?;
    let slots = app
        .state::<settings::Store>()
        .current
        .lock()
        .map_err(|_| "settings lock unavailable".to_string())?
        .skin_slots
        .clone();
    emit_skins_updated(&app, &slots);
    Ok(Some(SkinSummary::from_manifest(installed.manifest, false)))
}

#[tauri::command]
pub fn skins_delete(
    app: AppHandle,
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
    id: String,
) -> Result<SkinSlots, String> {
    settings_only(&window)?;
    store.delete_user_skin(&id)?;
    let updated = preferences::change(
        &app,
        move |s| {
            let mut next = s.clone();
            next.skin_slots.clear_deleted(&id);
            Ok(next)
        },
        None,
    )?;
    emit_skins_updated(&app, &updated.skin_slots);
    crate::wallpaper::configure(&app, &updated);
    crate::widgets::configure(&app, &updated);
    crate::taskbar::configure(&app, &updated);
    Ok(updated.skin_slots)
}

#[tauri::command]
pub fn skins_apply_slot(
    app: AppHandle,
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
    surface: String,
    skin_id: String,
) -> Result<SkinSlots, String> {
    settings_only(&window)?;
    let surface_norm = surface.trim().to_ascii_lowercase();
    if !matches!(
        surface_norm.as_str(),
        "notch" | "dock" | "settings" | "wallpaper" | "widgets" | "taskbar"
    ) {
        return Err(format!("Unsupported skin surface '{surface}'."));
    }
    let (manifest, _, _) = store
        .find(&skin_id)
        .ok_or_else(|| format!("Skin pack '{skin_id}' is not installed."))?;
    // Adaptive glass can use the required accent token of any validated pack.
    if surface_norm != "taskbar" && !manifest.surfaces.iter().any(|s| s == &surface_norm) && skin_id != "default" {
        return Err(format!(
            "Skin '{}' does not include a '{surface_norm}' surface.",
            manifest.name
        ));
    }
    let updated = preferences::change(
        &app,
        move |s| {
            let mut next = s.clone();
            next.skin_slots.set(&surface_norm, skin_id);
            Ok(next)
        },
        None,
    )?;
    emit_skins_updated(&app, &updated.skin_slots);
    crate::wallpaper::configure(&app, &updated);
    crate::widgets::configure(&app, &updated);
    crate::taskbar::configure(&app, &updated);
    Ok(updated.skin_slots)
}

#[tauri::command]
pub fn skins_apply_pack(
    app: AppHandle,
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
    skin_id: String,
) -> Result<SkinSlots, String> {
    settings_only(&window)?;
    let (manifest, _, _) = store
        .find(&skin_id)
        .ok_or_else(|| format!("Skin pack '{skin_id}' is not installed."))?;
    let surfaces = manifest.surfaces.clone();
    let updated = preferences::change(
        &app,
        move |s| {
            let mut next = s.clone();
            if skin_id == "default" {
                next.skin_slots = SkinSlots::default();
            } else {
                for surface in &surfaces {
                    next.skin_slots.set(surface, skin_id.clone());
                }
            }
            Ok(next)
        },
        None,
    )?;
    emit_skins_updated(&app, &updated.skin_slots);
    crate::wallpaper::configure(&app, &updated);
    crate::widgets::configure(&app, &updated);
    crate::taskbar::configure(&app, &updated);
    Ok(updated.skin_slots)
}

#[tauri::command]
pub fn skins_resolved_surface(
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
    settings_store: tauri::State<'_, settings::Store>,
    surface: String,
) -> Result<ResolvedSurfaceSkin, String> {
    shell_or_settings(&window)?;
    let surface_norm = surface.trim().to_ascii_lowercase();
    if !matches!(
        surface_norm.as_str(),
        "notch" | "dock" | "settings" | "wallpaper" | "widgets" | "taskbar"
    ) {
        return Err(format!("Unsupported live skin surface '{surface}'."));
    }
    let slots = settings_store
        .current
        .lock()
        .map_err(|_| "settings lock unavailable".to_string())?
        .skin_slots
        .clone();
    Ok(store.resolve_surface(&surface_norm, &slots))
}

#[tauri::command]
pub fn skins_export_pack(
    app: AppHandle,
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
    skin_id: String,
) -> Result<Option<ExportedSkinResult>, String> {
    settings_only(&window)?;
    let (manifest, _, _) = store
        .find(&skin_id)
        .ok_or_else(|| format!("Skin pack '{skin_id}' is not installed."))?;
    let suggested = format!("{}.startskin", manifest.id);
    let chosen = preferences::on_main(&app, move |a| {
        let win = a
            .get_webview_window("settings")
            .ok_or_else(|| "Settings window unavailable.".to_string())?;
        dialog::save_startskin(&win, &suggested)
    })?;
    let Some(path) = chosen else {
        return Ok(None);
    };
    let exported = store.export_pack_to(&skin_id, &path)?;
    Ok(Some(exported))
}

#[tauri::command]
pub fn skins_export_mix(
    app: AppHandle,
    window: WebviewWindow,
    store: tauri::State<'_, SkinStore>,
    settings_store: tauri::State<'_, settings::Store>,
    name: String,
    author: String,
) -> Result<Option<ExportedSkinResult>, String> {
    settings_only(&window)?;
    let clean_name = sanitize_mix_text("name", &name, 64, false)?;
    let clean_author = sanitize_mix_text("author", &author, 64, true)?;
    let suggested = format!("{}.startskin", derive_mix_skin_id(&clean_name));
    let chosen = preferences::on_main(&app, move |a| {
        let win = a
            .get_webview_window("settings")
            .ok_or_else(|| "Settings window unavailable.".to_string())?;
        dialog::save_startskin(&win, &suggested)
    })?;
    let Some(path) = chosen else {
        return Ok(None);
    };
    let slots = settings_store
        .current
        .lock()
        .map_err(|_| "settings lock unavailable".to_string())?
        .skin_slots
        .clone();
    let exported = store.export_mix_to(&slots, &clean_name, &clean_author, &path)?;
    Ok(Some(exported))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn sample_png_bytes() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 59, 78, 255]));
        let mut buf = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)
            .unwrap();
        buf
    }

    fn valid_manifest_json(id: &str) -> String {
        serde_json::json!({
            "schema": 1,
            "id": id,
            "name": "Neon Pulse",
            "author": "Test Creator",
            "version": "1.2.0",
            "category": "Custom",
            "description": "Declarative custom test pack.",
            "surfaces": ["notch", "dock", "settings"],
            "tokens": {
                "accent": "#00e5ff",
                "accent_soft": "rgba(0, 229, 255, 0.22)",
                "surface_bg": "#0b1018",
                "surface_border": "rgba(0, 229, 255, 0.35)",
                "glow": "rgba(0, 229, 255, 0.45)",
                "radius_scale": 1.0
            },
            "notch": {
                "mascot_asset": "assets/mascot.png",
                "mascot_kind": "image",
                "label": "Neon Mascot"
            },
            "dock": {
                "wheel_style": "neon-ring",
                "rim_accent": "#00e5ff",
                "center_asset": "assets/mascot.png"
            },
            "settings": {
                "card_tint": "rgba(0, 229, 255, 0.08)"
            },
            "wallpaper": { "mode": "future-ambient" }
        })
        .to_string()
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = fs::File::create(path).unwrap();
        let mut w = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in entries {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn valid_startskin_import_resolve_export_delete_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());
        let zip_path = tmp.path().join("neon-pulse.startskin");
        let manifest = valid_manifest_json("neon-pulse");
        let png = sample_png_bytes();
        write_zip(
            &zip_path,
            &[
                ("manifest.json", manifest.as_bytes()),
                ("assets/mascot.png", &png),
            ],
        );

        let installed = archive::validate_and_install(&zip_path, &store.root).unwrap();
        assert_eq!(installed.manifest.id, "neon-pulse");
        assert!(installed.manifest.wallpaper.is_some());

        let all = store.list_all();
        assert_eq!(all.len(), 7); // 6 built-ins + 1 imported
        assert!(all.iter().any(|s| s.id == "neon-pulse" && !s.builtin));

        let mut slots = SkinSlots::default();
        slots.set("notch", "neon-pulse".into());
        slots.set("dock", "chrono-core".into());
        slots.set("settings", "apex-gt".into());

        let notch = store.resolve_surface("notch", &slots);
        assert_eq!(notch.skin_id, "neon-pulse");
        assert_eq!(notch.mascot_kind.as_deref(), Some("image"));
        assert!(notch
            .mascot_data_url
            .as_deref()
            .unwrap()
            .starts_with("data:image/png;base64,"));

        let dock = store.resolve_surface("dock", &slots);
        assert_eq!(dock.skin_id, "chrono-core");

        let settings_skin = store.resolve_surface("settings", &slots);
        assert_eq!(settings_skin.skin_id, "apex-gt");

        // Export / pack round-trip
        let exported = tmp.path().join("exported.startskin");
        archive::pack_skin_dir(&installed.dir, &exported).unwrap();
        assert!(exported.exists());

        // Delete user skin works
        store.delete_user_skin("neon-pulse").unwrap();
        assert!(store.find("neon-pulse").is_none());
        // Resolving deleted skin falls back cleanly to default
        let fallback = store.resolve_surface("notch", &slots);
        assert_eq!(fallback.skin_id, "default");
    }

    #[test]
    fn rejects_zip_slip_and_forbidden_extensions() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());
        let manifest = valid_manifest_json("evil-pack");
        let png = sample_png_bytes();

        // 1. Zip-Slip
        let slip = tmp.path().join("slip.startskin");
        write_zip(
            &slip,
            &[
                ("manifest.json", manifest.as_bytes()),
                ("../evil.png", &png),
            ],
        );
        let err = archive::validate_and_install(&slip, &store.root).unwrap_err();
        assert!(err.to_lowercase().contains("unsafe") || err.to_lowercase().contains("traversal"));

        // 2. Forbidden .js, .html, .svg, .exe
        for bad_name in [
            "assets/payload.js",
            "assets/page.html",
            "assets/vector.svg",
            "assets/run.exe",
        ] {
            let bad_zip = tmp.path().join("bad.startskin");
            write_zip(
                &bad_zip,
                &[
                    ("manifest.json", manifest.as_bytes()),
                    ("assets/mascot.png", &png),
                    (bad_name, b"alert(1)"),
                ],
            );
            let err = archive::validate_and_install(&bad_zip, &store.root).unwrap_err();
            assert!(
                err.to_lowercase().contains("forbidden") || err.to_lowercase().contains("blocked"),
                "expected rejection for {bad_name}, got: {err}"
            );
        }
    }

    #[test]
    fn rejects_css_injection_in_tokens_and_builtin_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());

        for bad_token in [
            "url(https://evil.example/a.png)",
            "red; background: url(https://evil)",
            "expression(alert(1))",
            "#ff0000; } body { display: none",
            "@import url(evil.css)",
        ] {
            let err = manifest::validate_color_token("tokens.accent", bad_token).unwrap_err();
            assert!(!err.is_empty());
        }

        // Rejects deleting built-in skins
        for id in builtin::BUILTIN_IDS {
            let err = store.delete_user_skin(id).unwrap_err();
            assert!(err.contains("cannot be deleted"));
        }
    }

    #[test]
    fn rejects_oversized_entry_and_spoofed_magic_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());
        let manifest = valid_manifest_json("spoof-pack");

        // Spoofed PNG (contains JS text instead of PNG magic bytes)
        let spoof = tmp.path().join("spoof.startskin");
        write_zip(
            &spoof,
            &[
                ("manifest.json", manifest.as_bytes()),
                ("assets/mascot.png", b"console.log('not a png')"),
            ],
        );
        let err = archive::validate_and_install(&spoof, &store.root).unwrap_err();
        assert!(err.to_lowercase().contains("valid png") || err.to_lowercase().contains("magic"));

        // Oversized asset (> 8 MiB uncompressed)
        let big = tmp.path().join("big.startskin");
        let huge = vec![b' '; (archive::MAX_ASSET_BYTES as usize) + 64];
        write_zip(
            &big,
            &[
                ("manifest.json", manifest.as_bytes()),
                ("assets/mascot.json", &huge),
            ],
        );
        let err = archive::validate_and_install(&big, &store.root).unwrap_err();
        assert!(err.contains("limit"));
    }

    #[test]
    fn wallpaper_startskin_accepts_valid_mp4_webm_and_rejects_spoofed_or_forbidden() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());

        let mp4_manifest = serde_json::json!({
            "schema": 1,
            "id": "cyber-horizon",
            "name": "Cyber Horizon",
            "author": "Test Creator",
            "version": "1.0.0",
            "category": "Wallpaper",
            "description": "Animated MP4 wallpaper skin pack.",
            "surfaces": ["wallpaper"],
            "tokens": {
                "accent": "#00e5ff",
                "accent_soft": "rgba(0, 229, 255, 0.22)",
                "surface_bg": "#0b1018",
                "surface_border": "rgba(0, 229, 255, 0.35)",
                "glow": "rgba(0, 229, 255, 0.45)",
                "radius_scale": 1.0
            },
            "wallpaper": {
                "media_asset": "assets/loop.mp4",
                "media_kind": "video",
                "fit": "cover",
                "label": "Cyber Loop"
            }
        })
        .to_string();

        // 1. Valid MP4 container succeeds
        let mp4_bytes = b"\0\0\0\x18ftypisom\0\0\0\0isommp42";
        let valid_mp4 = tmp.path().join("valid-mp4.startskin");
        write_zip(
            &valid_mp4,
            &[
                ("manifest.json", mp4_manifest.as_bytes()),
                ("assets/loop.mp4", mp4_bytes),
            ],
        );
        let installed = archive::validate_and_install(&valid_mp4, &store.root).unwrap();
        assert_eq!(installed.manifest.id, "cyber-horizon");
        let mut slots = SkinSlots::default();
        slots.set("wallpaper", "cyber-horizon".into());
        let resolved = store.resolve_surface("wallpaper", &slots);
        assert_eq!(resolved.skin_id, "cyber-horizon");
        assert_eq!(resolved.wallpaper_kind.as_deref(), Some("video"));
        assert!(resolved
            .wallpaper_media_path
            .as_deref()
            .unwrap()
            .ends_with("loop.mp4"));

        // 2. Valid WebM container succeeds
        let webm_manifest = mp4_manifest
            .replace("cyber-horizon", "cyber-webm")
            .replace("loop.mp4", "loop.webm");
        let webm_bytes = b"\x1a\x45\xdf\xa3\x93\x42\x82\x84webm\0\0\0\0";
        let valid_webm = tmp.path().join("valid-webm.startskin");
        write_zip(
            &valid_webm,
            &[
                ("manifest.json", webm_manifest.as_bytes()),
                ("assets/loop.webm", webm_bytes),
            ],
        );
        let installed_w = archive::validate_and_install(&valid_webm, &store.root).unwrap();
        assert_eq!(installed_w.manifest.id, "cyber-webm");

        // 3. Spoofed MP4 magic bytes rejected
        let spoof_mp4 = tmp.path().join("spoof-mp4.startskin");
        write_zip(
            &spoof_mp4,
            &[
                ("manifest.json", mp4_manifest.as_bytes()),
                ("assets/loop.mp4", b"<script>alert(1)</script>"),
            ],
        );
        let err = archive::validate_and_install(&spoof_mp4, &store.root).unwrap_err();
        assert!(err.to_lowercase().contains("magic") || err.to_lowercase().contains("valid"));

        // 4. Spoofed WebM magic bytes rejected
        let spoof_webm = tmp.path().join("spoof-webm.startskin");
        write_zip(
            &spoof_webm,
            &[
                ("manifest.json", webm_manifest.as_bytes()),
                ("assets/loop.webm", b"\x1a\x45\xdf\xa3matroska"),
            ],
        );
        let err = archive::validate_and_install(&spoof_webm, &store.root).unwrap_err();
        assert!(err.to_lowercase().contains("magic") || err.to_lowercase().contains("valid"));

        // 5. Forbidden .js / .html alongside wallpaper rejected
        let bad_js = tmp.path().join("bad-js.startskin");
        write_zip(
            &bad_js,
            &[
                ("manifest.json", mp4_manifest.as_bytes()),
                ("assets/loop.mp4", mp4_bytes),
                ("assets/evil.js", b"evil()"),
            ],
        );
        let err = archive::validate_and_install(&bad_js, &store.root).unwrap_err();
        assert!(err.to_lowercase().contains("forbidden") || err.to_lowercase().contains("blocked"));
    }

    #[test]
    fn curated_packs_export_validate_reimport_and_resolve_all_six_surfaces() {
        let out_dir = tempfile::tempdir().unwrap();
        let store_dir = tempfile::tempdir().unwrap();
        let store = SkinStore::new(store_dir.path());

        let catalog = pack_gen::export_curated_packs(out_dir.path()).unwrap();
        assert_eq!(catalog.schema, 1);
        assert_eq!(catalog.packs.len(), 5);

        for entry in &catalog.packs {
            assert_eq!(entry.sha256.len(), 64);
            assert!(entry.bytes > 0 && entry.bytes < 50 * 1024);
            assert_eq!(entry.surfaces.len(), 6);

            let archive_path = out_dir.path().join(&entry.filename);
            assert!(archive_path.is_file(), "missing {}", entry.filename);

            // 1. Strict security validate
            let validated = archive::validate_archive(&archive_path).unwrap();
            assert_eq!(validated.id, entry.id);

            // 2. Full atomic re-import
            let installed = archive::validate_and_install(&archive_path, &store.root).unwrap();
            assert_eq!(installed.manifest.id, entry.id);

            // 3. Resolve all 6 surfaces
            let mut slots = SkinSlots::default();
            for surface in ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"] {
                slots.set(surface, entry.id.clone());
            }
            for surface in ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"] {
                let resolved = store.resolve_surface(surface, &slots);
                assert_eq!(resolved.skin_id, entry.id);
                assert_eq!(resolved.tokens.accent, entry.palette.accent);
                assert!(!resolved.builtin);
            }
        }
    }

    #[test]
    fn export_mix_composes_six_surfaces_validates_reimports_and_resolves() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());

        // Mix 6 different built-in skins across all 6 surfaces
        let mut slots = SkinSlots::default();
        slots.set("notch", "solar-ki".into());
        slots.set("dock", "chrono-core".into());
        slots.set("taskbar", "apex-gt".into());
        slots.set("wallpaper", "neon-cyber".into());
        slots.set("widgets", "nord-frost".into());
        slots.set("settings", "default".into());

        let mix_zip = tmp.path().join("my-custom-mix.startskin");
        let exported = store
            .export_mix_to(&slots, "Solar Chrono Apex Mix", "Studio Tester", &mix_zip)
            .unwrap();
        assert_eq!(exported.id, "solar-chrono-apex-mix");
        assert!(exported.bytes > 0);
        assert!(mix_zip.is_file());

        // Validate & re-import into a fresh store
        let validated = archive::validate_archive(&mix_zip).unwrap();
        assert_eq!(validated.id, "solar-chrono-apex-mix");
        let fresh_dir = tempfile::tempdir().unwrap();
        let fresh_store = SkinStore::new(fresh_dir.path());
        let installed = archive::validate_and_install(&mix_zip, &fresh_store.root).unwrap();
        assert_eq!(installed.manifest.id, "solar-chrono-apex-mix");

        // Equip the re-imported mix across all 6 surfaces and verify each surface kept its mixed config
        let mut mixed_slots = SkinSlots::default();
        for surface in ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"] {
            mixed_slots.set(surface, installed.manifest.id.clone());
        }
        let notch = fresh_store.resolve_surface("notch", &mixed_slots);
        assert_eq!(notch.label.as_deref(), Some("Ki Energy Orb"));
        let dock = fresh_store.resolve_surface("dock", &mixed_slots);
        assert_eq!(dock.wheel_style.as_deref(), Some("chrono-dial"));
        assert_eq!(dock.rim_accent.as_deref(), Some("#3df58a"));
        let taskbar = fresh_store.resolve_surface("taskbar", &mixed_slots);
        assert_eq!(taskbar.taskbar_tint_hex.as_deref(), Some("#1c0c12"));
        assert_eq!(taskbar.taskbar_rim_accent.as_deref(), Some("#ff3b4e"));
        let wallpaper = fresh_store.resolve_surface("wallpaper", &mixed_slots);
        assert_eq!(wallpaper.label.as_deref(), Some("Neon Synthwave Grid"));
        let widgets = fresh_store.resolve_surface("widgets", &mixed_slots);
        assert_eq!(widgets.widgets_accent.as_deref(), Some("#88c0d0"));
        assert_eq!(widgets.widgets_clock_style.as_deref(), Some("arctic-minimal"));

        // Also test collision-free asset merging when two user skins share "assets/mascot.png"
        let png = sample_png_bytes();
        let user_zip = tmp.path().join("user-a.startskin");
        write_zip(
            &user_zip,
            &[
                ("manifest.json", valid_manifest_json("user-a").as_bytes()),
                ("assets/mascot.png", &png),
            ],
        );
        archive::validate_and_install(&user_zip, &store.root).unwrap();

        let mut asset_slots = SkinSlots::default();
        asset_slots.set("notch", "user-a".into());
        asset_slots.set("dock", "user-a".into());
        let merged_zip = tmp.path().join("asset-mix.startskin");
        store
            .export_mix_to(&asset_slots, "Asset Collision Test", "QA", &merged_zip)
            .unwrap();
        let checked = archive::validate_archive(&merged_zip).unwrap();
        assert_eq!(
            checked.notch.as_ref().and_then(|n| n.mascot_asset.as_deref()),
            Some("assets/notch-mascot.png")
        );
        assert_eq!(
            checked.dock.as_ref().and_then(|d| d.center_asset.as_deref()),
            Some("assets/dock-mascot.png")
        );
    }

    #[test]
    fn export_mix_sanitizes_malicious_names_and_authors() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());
        let slots = SkinSlots::default();

        // Empty or traversal-only names rejected
        for bad in ["", "   ", "../../../", "\\\\://*?<>|"] {
            let err = store.compose_mix_pack(&slots, bad, "Author").unwrap_err();
            assert!(err.to_lowercase().contains("empty"), "expected empty error for {bad:?}, got {err}");
        }

        // Path traversal characters stripped, oversized strings clamped, empty author defaulted
        let huge_name = format!("../../Evil:Name/{}", "x".repeat(120));
        let (manifest, _) = store.compose_mix_pack(&slots, &huge_name, "   ").unwrap();
        assert!(manifest.name.len() <= 64);
        assert!(!manifest.name.contains(".."));
        assert!(!manifest.name.contains('/'));
        assert!(!manifest.name.contains(':'));
        assert_eq!(manifest.author, "Start Up Creator");
        assert!(manifest.id.len() <= 48);
        assert!(manifest::validate_skin_id(&manifest.id).is_ok());

        // Built-in / reserved names get safe non-colliding mix- prefix
        for reserved in ["apex-gt", "neon-cyber", "nord-frost", "con", "nul"] {
            let id = derive_mix_skin_id(reserved);
            assert!(
                id.starts_with("mix-") && !builtin::is_builtin(&id),
                "expected safe prefixed id for {reserved}, got {id}"
            );
            assert!(manifest::validate_skin_id(&id).is_ok());
        }
    }

    #[test]
    #[ignore]
    fn generate_repo_curated_packs_and_manifest() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let dist_dir = repo_root.join("dist-skins");
        let manifest_path = repo_root.join("docs").join("COMMUNITY_SKINS_MANIFEST.json");
        let catalog = pack_gen::write_curated_packs_and_manifest(&dist_dir, &manifest_path).unwrap();
        assert_eq!(catalog.packs.len(), 5);
    }
}
