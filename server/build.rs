// The web app (web/dist) is embedded in release builds. Make sure the folder exists so the
// server also compiles before the web app has been built, for example for unit tests.
// For Windows, the program also gets its icon (assets/icon.ico).
fn main() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
    let _ = std::fs::create_dir_all(dist);
    println!("cargo:rerun-if-changed=../web/dist");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.compile().expect("cannot add the program icon");
    }
}
