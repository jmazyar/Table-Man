//! The TableMan program for computers and servers. Everything is in the library (lib.rs).

// The Windows app has no console window; its messages go to tableman.log in the data folder.
#![cfg_attr(all(windows, feature = "desktop"), windows_subsystem = "windows")]

fn main() {
    tableman::main();
}
