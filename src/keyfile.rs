//! Schlüsseldatei anlegen (nur PC; Android bindet vault.rs ohne sha2 ein).

/// Neue Schlüsseldatei im KeePass-Format 2.0 (.keyx), wie KeePassXC sie anlegt.
pub fn new_keyfile() -> Result<Vec<u8>, String> {
    use sha2::Digest;
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|e| e.to_string())?;
    let hex: String = key.iter().map(|b| format!("{b:02X}")).collect();
    let groups: Vec<String> = hex.as_bytes().chunks(8).map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    let lines: Vec<String> = groups.chunks(4).map(|g| format!("            {}", g.join(" "))).collect();
    let hash: String = sha2::Sha256::digest(key)[..4].iter().map(|b| format!("{b:02X}")).collect();
    Ok(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<KeyFile>\n    <Meta>\n        <Version>2.0</Version>\n    </Meta>\n    <Key>\n        <Data Hash=\"{hash}\">\n{}\n        </Data>\n    </Key>\n</KeyFile>\n", lines.join("\n")).into_bytes())
}

