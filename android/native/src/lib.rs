//! The bridge between the Android app (android/app, class Native) and the TableMan server.
//! Every function returns quickly except `start`, which waits until the server listens.

use jni::{
    objects::{JClass, JString},
    sys::jstring,
    JNIEnv,
};

fn text(env: &mut JNIEnv, value: String) -> jstring {
    env.new_string(value).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Starts TableMan with its data in `dataDir`. Returns "" when it runs, else why it could not start.
#[no_mangle]
pub extern "system" fn Java_io_github_jmazyar_tableman_Native_start(mut env: JNIEnv, _: JClass, data_dir: JString) -> jstring {
    let dir: String = match env.get_string(&data_dir) {
        Ok(dir) => dir.into(),
        Err(_) => return text(&mut env, "No data folder was given.".into()),
    };
    let result = std::panic::catch_unwind(|| tableman::embedded::start(&dir)).unwrap_or_else(|_| Err("TableMan stopped unexpectedly while starting.".into()));
    text(&mut env, result.err().unwrap_or_default())
}

/// What the screen shows, as JSON; "null" before TableMan runs.
#[no_mangle]
pub extern "system" fn Java_io_github_jmazyar_tableman_Native_status(mut env: JNIEnv, _: JClass) -> jstring {
    let json = std::panic::catch_unwind(tableman::embedded::status_json).unwrap_or_else(|_| "null".into());
    text(&mut env, json)
}

/// "Back up now"; the status shows the result.
#[no_mangle]
pub extern "system" fn Java_io_github_jmazyar_tableman_Native_backUp(_: JNIEnv, _: JClass) {
    let _ = std::panic::catch_unwind(tableman::embedded::back_up);
}
