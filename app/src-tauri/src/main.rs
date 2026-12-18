// Prevents an additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Started again by Anubis with administrator rights: serve raw disk
    // access and exit, without opening a window.
    if let Some(code) = anubis_helper::serve_from_args() {
        std::process::exit(code);
    }
    anubis_lib::run()
}
