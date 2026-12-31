//! Launches the native Dixi control and projection windows.

fn main() {
    let root = std::env::var_os("DIXI_CONFIG_ROOT")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config/dixi"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from(".dixi"));
    let options = dixi_app::app::NativeLaunchOptions {
        settings: dixi_core::settings::Settings::default(),
        config_root: root,
        camera_id: None,
        monitor_id: None,
        replay: None,
        record: None,
        start_calibration: false,
    };
    if let Err(err) = dixi_app::app::launch_native(options) {
        eprintln!("dixi-ui: {err}");
        std::process::exit(1);
    }
}
