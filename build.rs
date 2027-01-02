include!("src/bauhilfe.rs");

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ohne_pdf)"); // nur der Leser im Browser setzt das
    // Build-Kennung: fortlaufende Nummer (Anzahl der Commits, + bei ungespeicherten Änderungen) und Bauzeit
    // (Unix-Sekunden, Anzeige in Ortszeit). Ohne Git oder bei gekürztem Verlauf gibt es keine Nummer.
    let git = |a: &[&str]| std::process::Command::new("git").args(a).output().ok().filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let build: u16 = git(&["rev-parse", "--is-shallow-repository"]).filter(|s| s == "false")
        .and_then(|_| git(&["rev-list", "--count", "HEAD"])).and_then(|s| s.parse().ok()).unwrap_or(0);
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let nummer = if build == 0 { String::new() } else { format!("{build}{}", if dirty { "+" } else { "" }) };
    println!("cargo:rustc-env=CARDFOLD_BUILD={nummer}");
    println!("cargo:rustc-env=CARDFOLD_BUILT={secs}");
    for p in ["src", "ui", "data/l10n", "data/builtin_types.json", ".git/HEAD", ".git/refs/heads", ".git/index"] { println!("cargo:rerun-if-changed={p}"); }
    let cfg = slint_build::CompilerConfiguration::new().with_style("material".into());
    slint_build::compile_with_config("ui/app.slint", cfg).expect("Slint-Oberfläche lässt sich nicht übersetzen");
    // Programmsymbol und Versionsangaben in die exe.
    println!("cargo:rerun-if-changed=ui/cardfold.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/cardfold.ico").set("ProductName", "Cardfold").set("FileDescription", "Cardfold");
        // Die Build-Nummer steht als vierte Stelle in der Dateiversion; der Installer liest sie dort.
        let teil = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let (gross, mittel, klein) = (teil("CARGO_PKG_VERSION_MAJOR"), teil("CARGO_PKG_VERSION_MINOR"), teil("CARGO_PKG_VERSION_PATCH"));
        res.set("FileVersion", &format!("{gross}.{mittel}.{klein}.{build}"));
        res.set_version_info(winresource::VersionInfo::FILEVERSION, gross << 48 | mittel << 32 | klein << 16 | u64::from(build));
        res.compile().expect("Programmsymbol lässt sich nicht einbauen");
    }
    // Banklogos fest einbauen, damit die exe ohne Logo-Ordner auskommt.
    // Ohne den privaten Ordner oder mit CARDFOLD_NUR_FREIE_LOGOS=1 (öffentliches Setup): nur die frei lizenzierten aus data/logos-frei.
    println!("cargo:rerun-if-env-changed=CARDFOLD_NUR_FREIE_LOGOS");
    let data = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("data");
    let nur_frei = std::env::var("CARDFOLD_NUR_FREIE_LOGOS").is_ok_and(|v| v == "1");
    let dir = if !nur_frei && data.join("logos").is_dir() { data.join("logos") } else { data.join("logos-frei") };
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<_> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "svg")).collect()).unwrap_or_default();
    nur_benutzte_motive(&mut names, &dir.with_file_name("designs"));
    names.sort();
    let mut out = String::from("pub static LOGOS: &[(&str, &[u8])] = &[\n");
    for p in names {
        out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", p.file_name().unwrap().to_string_lossy(), p.display().to_string()));
    }
    out.push_str("];\n");
    out.push_str(&designs_zeile(&dir.with_file_name("designs")));
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("logos.rs"), out).unwrap();
}
