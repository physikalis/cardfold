// Für die Bauskripte von PC, Handy und Leser (per include!): Kartenmotive, die kein Design in data/designs nennt
// (ältere Fassungen im privaten Logo-Ordner), werden nicht eingebaut. Andere Logos bleiben alle drin.
fn nur_benutzte_motive(names: &mut Vec<std::path::PathBuf>, designs: &std::path::Path) {
    println!("cargo:rerun-if-changed={}", designs.display());
    let text: String = std::fs::read_dir(designs).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| std::fs::read_to_string(p).ok()).collect()).unwrap_or_default();
    if text.is_empty() { return; }
    names.retain(|p| {
        let n = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        // „<Motiv> logos“ ist die Logo-Ebene über einem eingebauten Motiv
        !n.contains(" motiv") || text.contains(&format!("logos/{}.svg", n.strip_suffix(" logos").unwrap_or(&n)))
    });
}
