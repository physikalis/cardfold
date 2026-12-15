//! Ersatz für src/datenort.rs im Leser: Es gibt keinen Datenordner. Eigene Ausweisvorlagen
//! (`vorlagen.rs`) werden deshalb nie gefunden; es gelten die eingebauten.
#![allow(dead_code)]

use std::path::PathBuf;

pub fn config_dir() -> PathBuf { PathBuf::from("/cardfold-leser-ohne-datenordner") }
pub fn cache_dir() -> PathBuf { config_dir() }
