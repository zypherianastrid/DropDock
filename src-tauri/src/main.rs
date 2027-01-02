#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

fn software_rendering_flag_path() -> Option<PathBuf> {
    dirs::data_local_dir()
        .or_else(dirs::home_dir)
        .map(|base| base.join("DropDock").join("software-rendering.flag"))
}

fn should_enable_software_rendering(args: &[String]) -> bool {
    if args.iter().any(|a| a == "--software-rendering") {
        return true;
    }
    software_rendering_flag_path().is_some_and(|p| p.exists())
}

fn apply_webview_gpu_flags(enable_software: bool) {
    if !enable_software {
        return;
    }
    const SW_FLAGS: &str = "--disable-gpu --disable-gpu-compositing --disable-gpu-sandbox";
    let existing = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
    if existing.contains("--disable-gpu") {
        return;
    }
    let next = if existing.trim().is_empty() {
        SW_FLAGS.to_owned()
    } else {
        format!("{} {SW_FLAGS}", existing.trim())
    };
    // Safe: called strictly at process entry before spawning any threads or WebView2.
    unsafe {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", next);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    apply_webview_gpu_flags(should_enable_software_rendering(&args));

    if let Err(err) = dropdock_lib::run() {
        eprintln!("DropDock fatal error: {err:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_software_rendering_cli_flag() {
        let args = vec!["dropdock.exe".to_owned(), "--software-rendering".to_owned()];
        assert!(should_enable_software_rendering(&args));
    }
}
