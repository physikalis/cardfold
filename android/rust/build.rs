include!("../../src/bauhilfe.rs");

fn main() {
    slint_build::compile_with_config("ui/android.slint", slint_build::CompilerConfiguration::new().with_style("material".into())).unwrap();
    // Skia ist C++: libc++_shared.so als Abhängigkeit eintragen (wird in jniLibs mitgeliefert).
    if std::env::var("TARGET").is_ok_and(|t| t.contains("android")) {
        println!("cargo:rustc-link-lib=dylib=c++_shared");
    }
    // Banklogos und Wappen fest einbauen wie in der Desktop-Version (Ordner data/logos, nur lokal, nicht im Repository).
    // Pfad zur Laufzeit des Bauskripts lesen: env!() hielte den Ordner fest, in dem das Skript zuerst übersetzt wurde.
    let data = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../data");
    // Ohne den privaten Ordner (öffentlicher Bau, F-Droid): nur die frei lizenzierten Logos aus data/logos-frei.
    // CARDFOLD_NUR_FREIE_LOGOS=1 erzwingt den öffentlichen Bau auch dann, wenn der private Ordner vorhanden ist (GitHub-Release, IzzyOnDroid).
    println!("cargo:rerun-if-env-changed=CARDFOLD_NUR_FREIE_LOGOS");
    let nur_frei = std::env::var("CARDFOLD_NUR_FREIE_LOGOS").is_ok_and(|v| v == "1");
    let dir = if !nur_frei && data.join("logos").is_dir() { data.join("logos") } else { data.join("logos-frei") };
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<_> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "svg")).collect()).unwrap_or_default();
    nur_benutzte_motive(&mut names, &data.join("designs"));
    names.sort();
    let mut out = String::from("pub static LOGOS: &[(&str, &[u8])] = &[\n");
    for p in names {
        out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", p.file_name().unwrap().to_string_lossy(), p.canonicalize().unwrap().display().to_string()));
    }
    out.push_str("];\n");
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("logos.rs"), out).unwrap();
}
