// Cardfold für iPhone/iPad (Vorstufe): startet die Rust-Bibliothek (android/rust, als staticlib gebaut).
// Slint/Winit übernimmt UIApplicationMain und die Fensterszene.
extern void cardfold_ios_main(void);

int main(int argc, char *argv[]) {
    (void)argc; (void)argv;
    cardfold_ios_main();
    return 0;
}
