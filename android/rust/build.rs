fn main() {
    slint_build::compile_with_config("ui/android.slint", slint_build::CompilerConfiguration::new().with_style("material".into())).unwrap();
    // Skia ist C++: libc++_shared.so als Abhängigkeit eintragen (wird in jniLibs mitgeliefert).
    if std::env::var("TARGET").is_ok_and(|t| t.contains("android")) {
        println!("cargo:rustc-link-lib=dylib=c++_shared");
    }
}
