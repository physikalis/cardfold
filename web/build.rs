// Banklogos fest einbauen (wie in der Desktopfassung).
// Öffentliche Fassung: CARDFOLD_OHNE_LOGOS=1 → keine Marken-Logos in der Datei (die bleiben lokal).
fn main() {
    let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../data/logos");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-env-changed=CARDFOLD_OHNE_LOGOS");
    let ohne = std::env::var_os("CARDFOLD_OHNE_LOGOS").is_some();
    let mut names: Vec<_> = if ohne { vec![] } else { std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "svg")).collect()).unwrap_or_default() };
    names.sort();
    let mut out = String::from("pub static LOGOS: &[(&str, &[u8])] = &[\n");
    for p in names {
        out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", p.file_stem().unwrap().to_string_lossy(), p.canonicalize().unwrap().display().to_string()));
    }
    out.push_str("];\n");
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("logos.rs"), out).unwrap();
}
