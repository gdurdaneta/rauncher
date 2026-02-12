//! Historial de lanzamientos: apps y comandos usados recientemente.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;

const HISTORY_MAX: usize = 50;
const HISTORY_FILE: &str = "history.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub key: String,      // nombre app o comando
    pub exec: String,     // comando a ejecutar
    pub is_app: bool,     // true = app, false = comando/url
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct HistoryFile {
    entries: VecDeque<HistoryEntry>,
}

fn history_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rauncher")
        .join(HISTORY_FILE)
}

/// Carga el historial desde disco.
pub fn load() -> VecDeque<HistoryEntry> {
    let path = history_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(data) = serde_json::from_str::<HistoryFile>(&content) {
            return data.entries;
        }
    }
    VecDeque::new()
}

/// Guarda el historial en disco.
fn save(entries: &VecDeque<HistoryEntry>) {
    let path = history_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let data = HistoryFile {
        entries: entries.clone(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&data) {
        let _ = fs::write(&path, json);
    }
}

/// Registra un lanzamiento y actualiza el historial.
pub fn record(entries: &mut VecDeque<HistoryEntry>, key: String, exec: String, is_app: bool) {
    let entry = HistoryEntry {
        key: key.clone(),
        exec: exec.clone(),
        is_app,
    };
    entries.retain(|e| !(e.key == key && e.exec == exec));
    entries.push_front(entry);
    while entries.len() > HISTORY_MAX {
        entries.pop_back();
    }
    save(entries);
}
