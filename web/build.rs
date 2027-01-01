// Banklogos und Wappen fest einbauen (wie in der Desktopfassung).
//
// Logo-Ordner: CARDFOLD_LOGOS (z. B. der Hauptordner, wenn in einem Worktree gebaut wird), sonst ../data/logos.
// Fassungen:
//   CARDFOLD_NUR_FREIE_LOGOS=1 → öffentliche Fassung: nur Dateien, die in ../data/logo-lizenzen.json
//                                 mit "frei": true stehen (gemeinfrei, CC0, CC BY, CC BY-SA; Nachweis in LIZENZEN.txt)
//   CARDFOLD_OHNE_LOGOS=1       → gar keine Logos
//   sonst                       → private Fassung mit allen Logos (nicht veröffentlichen)
// Alle Pfade werden zur Laufzeit des Bauskripts über CARGO_MANIFEST_DIR bestimmt, nicht über env!().
use std::path::PathBuf;

include!("../src/bauhilfe.rs");

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ohne_pdf)");
    println!("cargo:rustc-cfg=ohne_pdf");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = std::env::var_os("CARDFOLD_LOGOS").map(PathBuf::from).unwrap_or_else(|| manifest.join("../data/logos"));
    let liste = manifest.join("../data/logo-lizenzen.json");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-changed={}", liste.display());
    for v in ["CARDFOLD_LOGOS", "CARDFOLD_OHNE_LOGOS", "CARDFOLD_NUR_FREIE_LOGOS"] {
        println!("cargo:rerun-if-env-changed={v}");
    }
    let ohne = std::env::var_os("CARDFOLD_OHNE_LOGOS").is_some();
    let nur_freie = std::env::var_os("CARDFOLD_NUR_FREIE_LOGOS").is_some();
    // Freigabeliste: alle Dateinamen mit "frei": true
    let freie: Option<std::collections::HashSet<String>> = nur_freie.then(|| {
        let text = std::fs::read_to_string(&liste).unwrap_or_else(|e| panic!("{} nicht lesbar: {e}", liste.display()));
        let json: serde_json::Value = serde_json::from_str(&text).expect("logo-lizenzen.json ist kein gültiges JSON");
        json.as_object()
            .expect("logo-lizenzen.json: Objekt erwartet")
            .iter()
            .filter(|(_, v)| v.get("frei").and_then(|f| f.as_bool()) == Some(true))
            .map(|(k, _)| k.clone())
            .collect()
    });
    let mut names: Vec<PathBuf> = if ohne {
        vec![]
    } else {
        std::fs::read_dir(&dir)
            .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "svg")).collect())
            .unwrap_or_default()
    };
    if let Some(freie) = &freie {
        names.retain(|p| p.file_name().is_some_and(|n| freie.contains(&*n.to_string_lossy())));
    }
    // Staatswappen werden nie eingebaut: Der Nutzer lädt seine eigene Datei (Wappen-Werkstatt), siehe www/app.js.
    names.retain(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("wappen ")));
    nur_benutzte_motive(&mut names, &manifest.join("../data/designs"));
    names.sort();
    let mut out = String::from("pub static LOGOS: &[(&str, &[u8])] = &[\n");
    for p in &names {
        out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", p.file_stem().unwrap().to_string_lossy(), p.canonicalize().unwrap().display().to_string()));
    }
    out.push_str("];\n");
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("logos.rs"), out).unwrap();
}
