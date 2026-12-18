// The web app (web/dist) is embedded in release builds. Make sure the folder exists so the
// server also compiles before the web app has been built, for example for unit tests.
fn main() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
    let _ = std::fs::create_dir_all(dist);
    println!("cargo:rerun-if-changed=../web/dist");
}
