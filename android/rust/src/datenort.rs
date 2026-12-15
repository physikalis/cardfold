//! Datenort auf dem Handy: der geschützte App-Speicher (`files`). Ersetzt `src/datenort.rs` der
//! PC-Fassung für die gemeinsamen Module (eigene Ausweisvorlagen unter `vorlagen`, Bankdaten).
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::OnceLock;

static ORDNER: OnceLock<PathBuf> = OnceLock::new();

/// Einmal beim Start: App-Speicher festlegen.
pub fn setzen(p: PathBuf) { let _ = ORDNER.set(p); }

/// Einstellungen, eigene Vorlagen, nachgeladene Bankdaten.
pub fn config_dir() -> PathBuf { ORDNER.get().cloned().unwrap_or_else(|| PathBuf::from(".")) }

pub fn cache_dir() -> PathBuf { config_dir() }
