//! Les anciens contenus de C1–C7, gardés sur l'ordinateur avant chaque écriture.

use super::fuji::SlotBackup;
use std::path::PathBuf;

fn folder() -> PathBuf {
    crate::recipe::data_dir().join("sauvegardes")
}

pub fn save(backup: &SlotBackup) -> Result<(), String> {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let fail = |e: String| tf!("can't back up the previous setting: {e}", "sauvegarde de l'ancien réglage impossible : {e}");
    std::fs::create_dir_all(folder()).map_err(|e| fail(e.to_string()))?;
    let json = serde_json::to_string(backup).map_err(|e| fail(e.to_string()))?;
    std::fs::write(folder().join(format!("C{}-{seconds:015}.json", backup.slot)), json).map_err(|e| fail(e.to_string()))
}

/// La sauvegarde la plus récente de cet emplacement.
pub fn latest(slot: u16) -> Option<SlotBackup> {
    let prefix = format!("C{slot}-");
    let newest = std::fs::read_dir(folder())
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)))
        .max()?;
    serde_json::from_str(&std::fs::read_to_string(newest).ok()?).ok()
}
