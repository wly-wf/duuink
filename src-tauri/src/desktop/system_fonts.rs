//! Enumerate installed outline font families through Windows, including TTC faces.
use std::{
    collections::{hash_map::DefaultHasher, BTreeMap},
    hash::{Hash, Hasher},
    sync::Mutex,
};
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use windows::Win32::{
    Foundation::LPARAM,
    Graphics::Gdi::{
        EnumFontFamiliesExW, GetDC, ReleaseDC, DEFAULT_CHARSET, LOGFONTW, TEXTMETRICW,
        TRUETYPE_FONTTYPE,
    },
};

#[derive(Clone, Serialize)]
pub(crate) struct SystemFont {
    pub id: String,
    pub name: String,
}

static FONT_CACHE: Mutex<Option<Vec<SystemFont>>> = Mutex::new(None);

pub(crate) fn valid_font_id(id: &str) -> bool {
    id.strip_prefix("system-").is_some_and(|id| {
        id.len() == 16 && id.bytes().all(|ch| ch.is_ascii_digit() || (b'a'..=b'f').contains(&ch))
    })
}

// Imported-font IDs from earlier settings now fall back to the default font.
pub(crate) fn deserialize_selection<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.filter(|id| valid_font_id(id)))
}

/// Deterministic, compiler-version-independent font identifier derived from
/// SHA-256 of the lowercased family name.
fn font_id(name: &str) -> String {
    let digest = Sha256::digest(name.to_lowercase().as_bytes());
    let mut hex = String::with_capacity(23);
    hex.push_str("system-");
    for byte in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// Legacy identifier algorithm kept strictly as a read fallback so previously
/// saved user font selections continue resolving after upgrades.
fn legacy_font_id(name: &str) -> String {
    let mut hash = DefaultHasher::new();
    name.to_lowercase().hash(&mut hash);
    format!("system-{:016x}", hash.finish())
}

unsafe extern "system" fn collect_font(
    font: *const LOGFONTW,
    _: *const TEXTMETRICW,
    kind: u32,
    context: LPARAM,
) -> i32 {
    if font.is_null() || kind & TRUETYPE_FONTTYPE == 0 {
        return 1;
    }
    // EnumFontFamiliesExW invokes this callback synchronously with our live map.
    let names = &mut *(context.0 as *mut BTreeMap<String, String>);
    let face = &(*font).lfFaceName;
    let length = face.iter().position(|ch| *ch == 0).unwrap_or(face.len());
    if let Ok(name) = String::from_utf16(&face[..length]) {
        if !name.is_empty() && !name.starts_with('@') {
            names.entry(name.to_lowercase()).or_insert(name);
        }
    }
    1
}

pub(crate) fn installed_fonts() -> Result<Vec<SystemFont>, String> {
    let mut names = BTreeMap::<String, String>::new();
    let query = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    unsafe {
        let dc = GetDC(None);
        if dc.0.is_null() {
            return Err("无法读取 Windows 字体列表。".into());
        }
        EnumFontFamiliesExW(
            dc,
            &query,
            Some(collect_font),
            LPARAM((&mut names as *mut BTreeMap<String, String>) as isize),
            0,
        );
        ReleaseDC(None, dc);
    }
    let fonts: Vec<SystemFont> = names
        .into_values()
        .map(|name| SystemFont {
            id: font_id(&name),
            name,
        })
        .collect();
    *FONT_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some(fonts.clone());
    Ok(fonts)
}

fn find_font_in(fonts: &[SystemFont], id: &str) -> Option<String> {
    fonts
        .iter()
        .find(|font| font.id == id || legacy_font_id(&font.name) == id)
        .map(|font| font.name.clone())
}

pub(crate) fn resolve(id: &str) -> Result<String, String> {
    if !valid_font_id(id) {
        return Err("系统字体标识无效。".into());
    }
    if let Some(cached) = FONT_CACHE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if let Some(name) = find_font_in(cached, id) {
            return Ok(name);
        }
    }
    let fonts = installed_fonts()?;
    find_font_in(&fonts, id).ok_or_else(|| "该系统字体已不可用，请重新选择字体。".into())
}

#[tauri::command]
pub(crate) async fn get_system_fonts() -> Result<Vec<SystemFont>, String> {
    tauri::async_runtime::spawn_blocking(installed_fonts)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn resolve_system_font(id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || resolve(&id))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerates_real_windows_fonts_without_duplicates_or_vertical_variants() {
        let fonts = installed_fonts().unwrap();
        assert!(!fonts.is_empty(), "Expected Windows installed outline fonts");
        let names: std::collections::HashSet<_> =
            fonts.iter().map(|font| font.name.to_lowercase()).collect();
        assert_eq!(names.len(), fonts.len());
        assert!(fonts
            .iter()
            .all(|font| !font.name.starts_with('@') && valid_font_id(&font.id)));
        assert_eq!(resolve(&fonts[0].id).unwrap(), fonts[0].name);
        assert_eq!(resolve(&legacy_font_id(&fonts[0].name)).unwrap(), fonts[0].name);
        assert!(resolve("system-0000000000000000").is_err());
        assert!(resolve("../Windows/Fonts/font.ttf").is_err());
        assert_eq!(font_id("Arial"), font_id("arial"));
        assert_ne!(font_id("Arial"), legacy_font_id("Arial"));
        println!("Detected {} installed font families", fonts.len());
    }
}
