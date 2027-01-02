include!("../../src/bauhilfe.rs");

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ohne_pdf)"); // nur der Leser im Browser setzt das
    // Version für die Einstellungen: Nummer aus der Cargo.toml des Hauptprogramms, Build = Anzahl der Commits (leer ohne Git oder bei gekürztem Verlauf).
    let git = |a: &[&str]| std::process::Command::new("git").args(a).output().ok().filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    for p in ["HEAD", "logs/HEAD"] {
        if let Some(p) = git(&["rev-parse", "--git-path", p]).filter(|p| std::path::Path::new(p).exists()) { println!("cargo:rerun-if-changed={p}"); }
    }
    let haupt = std::fs::read_to_string("../../Cargo.toml").unwrap_or_default();
    let version = haupt.lines().find_map(|z| z.strip_prefix("version = \"")).map(|v| v.trim_end_matches('"')).unwrap_or(env!("CARGO_PKG_VERSION"));
    let build = git(&["rev-parse", "--is-shallow-repository"]).filter(|s| s == "false").and_then(|_| git(&["rev-list", "--count", "HEAD"])).unwrap_or_default();
    println!("cargo:rustc-env=CARDFOLD_STAND={version}{}", if build.is_empty() { String::new() } else { format!(" · Build {build}") });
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
    out.push_str(&designs_zeile(&data.join("designs")));
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("logos.rs"), out).unwrap();
}
