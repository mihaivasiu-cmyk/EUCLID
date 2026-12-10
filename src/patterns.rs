//! Saved patterns: one JSON file per pattern in
//! `~/Documents/Euclid Eight/Patterns`, so they're available in every Live set.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedPattern {
    pub name: String,
    /// Track it was saved from (Kick, Snare, ...)
    pub from: String,
    pub pulses: i32,
    pub steps: i32,
    pub rotate: i32,
    /// Hand-edited hits, if the pattern was edited.
    pub custom: Option<Vec<bool>>,
    pub vel: Vec<f32>,
    /// The whole pattern with chance and rolls (0.5 and later).
    #[serde(default)]
    pub pat: Option<crate::project::TrackPat>,
}

pub fn library_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Documents").join("Euclid Eight").join("Patterns"))
}

/// Patterns in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<(PathBuf, SavedPattern)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(std::time::SystemTime, PathBuf, SavedPattern)> = rd
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
        .filter_map(|e| {
            let p = e.path();
            let pat: SavedPattern = serde_json::from_str(&std::fs::read_to_string(&p).ok()?).ok()?;
            let t = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            Some((t, p, pat))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.name.cmp(&b.2.name)));
    out.into_iter().map(|(_, p, s)| (p, s)).collect()
}

/// Save `pat` into `dir`, never overwriting an existing file.
pub fn save(dir: &Path, pat: &SavedPattern) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Can't create the pattern folder: {e}"))?;
    let base: String = pat
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let base = if base.is_empty() { "Pattern".to_string() } else { base };
    let mut path = dir.join(format!("{base}.json"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base} {n}.json"));
        n += 1;
    }
    let json = serde_json::to_string_pretty(pat).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("Can't save the pattern: {e}"))?;
    Ok(path)
}

/// Next free "Kick 3" style name for patterns saved from `track`.
pub fn next_name(dir: &Path, track: &str) -> String {
    let n = list(dir).iter().filter(|(_, p)| p.from == track).count() + 1;
    format!("{track} {n}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_list_and_no_overwrite() {
        let dir = std::env::temp_dir().join(format!("euclid-patterns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = SavedPattern { name: "Kick 1 · E(4,16)".into(), from: "Kick".into(), pulses: 4, steps: 16, rotate: 0, custom: None, vel: vec![1.0; 32], pat: None };
        let a = save(&dir, &p).unwrap();
        let b = save(&dir, &p).unwrap();
        assert_ne!(a, b);
        assert!(a.file_name().unwrap().to_string_lossy().starts_with("Kick 1 E 4 16"));
        let l = list(&dir);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].1, p);
        assert_eq!(next_name(&dir, "Kick"), "Kick 3");
        assert_eq!(next_name(&dir, "Snare"), "Snare 1");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_folder_lists_nothing() {
        assert!(list(Path::new("/nonexistent/euclid/patterns")).is_empty());
    }
}
