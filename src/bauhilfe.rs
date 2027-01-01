// Für die Bauskripte von PC, Handy und Leser (per include!): Kartenmotive, die kein Design in data/designs nennt
// (ältere Fassungen im privaten Logo-Ordner), werden nicht eingebaut. Andere Logos bleiben alle drin.
fn nur_benutzte_motive(names: &mut Vec<std::path::PathBuf>, designs: &std::path::Path) {
    println!("cargo:rerun-if-changed={}", designs.display());
    let text: String = std::fs::read_dir(designs).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| std::fs::read_to_string(p).ok()).collect()).unwrap_or_default();
    let text = text + &designs_privat(designs).map(|p| std::fs::read_to_string(p).unwrap_or_default()).unwrap_or_default();
    if text.is_empty() { return; }
    names.retain(|p| {
        let n = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        // „<Motiv> logos“ ist die Logo-Ebene über einem eingebauten Motiv
        !n.contains(" motiv") || text.contains(&format!("logos/{}.svg", n.strip_suffix(" logos").unwrap_or(&n)))
    });
}

// Eigene Kartendesigns, die nicht im Repository liegen dürfen (fremde Marken): „designs privat.paket“ im privaten
// Logo-Ordner. Lokale Bauten enthalten sie fest, öffentliche haben den Ordner nicht.
fn designs_privat(designs: &std::path::Path) -> Option<std::path::PathBuf> {
    let p = designs.with_file_name("logos").join("designs privat.paket");
    let nur_frei = std::env::var_os("CARDFOLD_NUR_FREIE_LOGOS").is_some();
    println!("cargo:rerun-if-changed={}", p.display());
    (!nur_frei && p.is_file()).then_some(p)
}

/// Zeile für die erzeugte logos.rs: das private Designpaket oder ein leerer Text.
#[allow(dead_code)]
fn designs_zeile(designs: &std::path::Path) -> String {
    match designs_privat(designs).and_then(|p| p.canonicalize().ok()) {
        Some(p) => format!("pub static DESIGNS: &str = include_str!({:?});\n", p.display().to_string()),
        None => "pub static DESIGNS: &str = \"\";\n".into(),
    }
}
