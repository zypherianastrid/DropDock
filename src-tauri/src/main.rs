#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(err) = dropdock_lib::run() {
        eprintln!("DropDock fatal error: {err:#}");
        std::process::exit(1);
    }
}
