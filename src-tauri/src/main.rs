//! The open-hm80 desktop app.

// Without this, release builds open a console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    hm80_app::run();
}
