fn main() {
    slint_build::compile_with_config("ui/android.slint", slint_build::CompilerConfiguration::new().with_style("material".into())).unwrap();
    // Skia ist C++: libc++_shared.so als Abhängigkeit eintragen (wird in jniLibs mitgeliefert).
    if std::env::var("TARGET").is_ok_and(|t| t.contains("android")) {
        println!("cargo:rustc-link-lib=dylib=c++_shared");
    }
    // Banklogos und Wappen fest einbauen wie in der Desktop-Version (Ordner data/logos, nur lokal, nicht im Repository).
    // Pfad zur Laufzeit des Bauskripts lesen: env!() hielte den Ordner fest, in dem das Skript zuerst übersetzt wurde.
    let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../data/logos");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<_> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "svg")).collect()).unwrap_or_default();
    names.sort();
    let mut out = String::from("pub static LOGOS: &[(&str, &[u8])] = &[\n");
    for p in names {
        out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", p.file_name().unwrap().to_string_lossy(), p.canonicalize().unwrap().display().to_string()));
    }
    out.push_str("];\n");
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("logos.rs"), out).unwrap();
}
