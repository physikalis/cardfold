fn main() {
    let cfg = slint_build::CompilerConfiguration::new().with_style("material".into());
    slint_build::compile_with_config("ui/app.slint", cfg).expect("Slint-Oberfläche lässt sich nicht übersetzen");
    // Programmsymbol und Versionsangaben in die exe.
    println!("cargo:rerun-if-changed=ui/cardfold.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/cardfold.ico").set("ProductName", "Cardfold").set("FileDescription", "Cardfold");
        res.compile().expect("Programmsymbol lässt sich nicht einbauen");
    }
    // Banklogos fest einbauen, damit die exe ohne Logo-Ordner auskommt.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/logos");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut names: Vec<_> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "svg")).collect()).unwrap_or_default();
    names.sort();
    let mut out = String::from("pub static LOGOS: &[(&str, &[u8])] = &[\n");
    for p in names {
        out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", p.file_name().unwrap().to_string_lossy(), p.display().to_string()));
    }
    out.push_str("];\n");
    std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("logos.rs"), out).unwrap();
}
