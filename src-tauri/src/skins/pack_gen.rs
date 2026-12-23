//! Reproducible builder for the 5 curated community `.startskin` packs and catalog manifest.
use super::{archive, builtin};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

pub const CURATED_PACK_IDS: &[&str] = &[
    "apex-gt",
    "solar-ki",
    "chrono-core",
    "neon-cyber",
    "nord-frost",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunityPalette {
    pub accent: String,
    pub surface_bg: String,
    pub surface_border: String,
    pub glow: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunityPackEntry {
    pub id: String,
    pub source_id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub description: String,
    pub surfaces: Vec<String>,
    pub palette: CommunityPalette,
    pub filename: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunitySkinsManifest {
    pub schema: u32,
    pub packs: Vec<CommunityPackEntry>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Exports all 5 curated showcase packs into `out_dir` (`<source_id>.startskin`),
/// self-validating every archive via `archive::validate_archive`.
pub fn export_curated_packs(out_dir: &Path) -> Result<CommunitySkinsManifest, String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("Create curated skins dir: {e}"))?;
    let mut packs = Vec::with_capacity(CURATED_PACK_IDS.len());

    for source_id in CURATED_PACK_IDS {
        let builtin_manifest = builtin::find_builtin(source_id)
            .ok_or_else(|| format!("Curated built-in skin '{source_id}' not found."))?;
        let filename = format!("{source_id}.startskin");
        let target = out_dir.join(&filename);
        let validated = archive::export_installed_pack(&builtin_manifest, None, &target)?;
        let raw = fs::read(&target).map_err(|e| format!("Read exported '{filename}': {e}"))?;
        let bytes = raw.len() as u64;
        let sha256 = sha256_hex(&raw);

        packs.push(CommunityPackEntry {
            id: validated.id,
            source_id: (*source_id).to_string(),
            name: validated.name,
            author: validated.author,
            version: validated.version,
            category: validated.category,
            description: validated.description,
            surfaces: validated.surfaces,
            palette: CommunityPalette {
                accent: validated.tokens.accent,
                surface_bg: validated.tokens.surface_bg,
                surface_border: validated.tokens.surface_border,
                glow: validated.tokens.glow,
            },
            filename,
            bytes,
            sha256,
        });
    }

    Ok(CommunitySkinsManifest { schema: 1, packs })
}

/// Exports all 5 curated packs to `out_dir` and writes the pretty JSON catalog to `manifest_path`.
#[allow(dead_code)]
pub fn write_curated_packs_and_manifest(
    out_dir: &Path,
    manifest_path: &Path,
) -> Result<CommunitySkinsManifest, String> {
    let catalog = export_curated_packs(out_dir)?;
    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create manifest dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(&catalog)
        .map_err(|e| format!("Serialize community skins manifest: {e}"))?;
    fs::write(manifest_path, format!("{json}\n"))
        .map_err(|e| format!("Write community skins manifest: {e}"))?;
    Ok(catalog)
}
