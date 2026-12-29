//! Config root resolution: `--config` flag, then `DIXI_CONFIG_DIR`, then the
//! platform config directory.

use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// Environment variable that overrides the config root.
pub const CONFIG_ROOT_ENV: &str = "DIXI_CONFIG_DIR";
/// Directory name created under the platform config directory.
pub const APP_DIR_NAME: &str = "dixi";

/// Resolves the config root from an explicit flag, the environment, or the platform.
#[must_use]
pub fn resolve_config_root(flag: Option<&Path>) -> PathBuf {
    let env_value: Option<OsString> = env::var_os(CONFIG_ROOT_ENV);
    let platform = platform_config_dir();
    resolve_with(flag, env_value.as_deref(), &platform)
}

/// Pure resolution rule used by [`resolve_config_root`] and tests.
///
/// Precedence: non-empty flag, non-empty environment value, `<platform>/dixi`.
#[must_use]
pub fn resolve_with(
    flag: Option<&Path>,
    env_value: Option<&OsStr>,
    platform_config_dir: &Path,
) -> PathBuf {
    if let Some(path) = flag.filter(|path| !path.as_os_str().is_empty()) {
        return path.to_path_buf();
    }
    if let Some(value) = env_value.filter(|value| !value.is_empty()) {
        return PathBuf::from(value);
    }
    platform_config_dir.join(APP_DIR_NAME)
}

fn platform_config_dir() -> PathBuf {
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"));
    let xdg = env::var_os("XDG_CONFIG_HOME");
    let appdata = env::var_os("APPDATA");
    platform_config_dir_from(home.as_deref(), xdg.as_deref(), appdata.as_deref())
}

fn platform_config_dir_from(
    home: Option<&OsStr>,
    xdg: Option<&OsStr>,
    appdata: Option<&OsStr>,
) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        let _ = (xdg, appdata);
        home.filter(|value| !value.is_empty()).map_or_else(
            || PathBuf::from("."),
            |value| Path::new(value).join("Library").join("Application Support"),
        )
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (home, xdg);
        appdata
            .filter(|value| !value.is_empty())
            .map_or_else(|| PathBuf::from("."), PathBuf::from)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = appdata;
        if let Some(value) = xdg.filter(|value| !value.is_empty() && Path::new(value).is_absolute())
        {
            return PathBuf::from(value);
        }
        home.filter(|value| !value.is_empty()).map_or_else(
            || PathBuf::from("."),
            |value| Path::new(value).join(".config"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dixi_core::settings::Settings;
    use dixi_core::store::Store;

    fn temp_root(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("dixi-paths-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn flag_wins_over_env_and_platform() {
        let resolved = resolve_with(
            Some(Path::new("/flag/root")),
            Some(OsStr::new("/env/root")),
            Path::new("/platform/config"),
        );
        assert_eq!(resolved, PathBuf::from("/flag/root"));
    }

    #[test]
    fn env_wins_over_platform() {
        let resolved = resolve_with(
            None,
            Some(OsStr::new("/env/root")),
            Path::new("/platform/config"),
        );
        assert_eq!(resolved, PathBuf::from("/env/root"));
    }

    #[test]
    fn empty_flag_and_env_fall_through_to_platform() {
        assert_eq!(
            resolve_with(
                Some(Path::new("")),
                Some(OsStr::new("")),
                Path::new("/platform/config"),
            ),
            PathBuf::from("/platform/config/dixi")
        );
        assert_eq!(
            resolve_with(None, None, Path::new("/platform/config")),
            PathBuf::from("/platform/config/dixi")
        );
    }

    #[test]
    fn env_name_is_stable() {
        assert_eq!(CONFIG_ROOT_ENV, "DIXI_CONFIG_DIR");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_platform_dir_uses_application_support() {
        let dir = platform_config_dir_from(
            Some(OsStr::new("/Users/luke")),
            Some(OsStr::new("/ignored")),
            None,
        );
        assert_eq!(
            dir,
            PathBuf::from("/Users/luke")
                .join("Library")
                .join("Application Support")
        );
        assert_eq!(
            platform_config_dir_from(None, None, None),
            PathBuf::from(".")
        );
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    fn linux_platform_dir_prefers_absolute_xdg_then_home() {
        let home = OsStr::new("/home/luke");
        assert_eq!(
            platform_config_dir_from(Some(home), Some(OsStr::new("/xdg")), None),
            PathBuf::from("/xdg")
        );
        assert_eq!(
            platform_config_dir_from(Some(home), Some(OsStr::new("relative")), None),
            PathBuf::from("/home/luke/.config")
        );
        assert_eq!(
            platform_config_dir_from(Some(home), Some(OsStr::new("")), None),
            PathBuf::from("/home/luke/.config")
        );
        assert_eq!(
            platform_config_dir_from(Some(home), None, None),
            PathBuf::from("/home/luke/.config")
        );
        assert_eq!(
            platform_config_dir_from(None, None, None),
            PathBuf::from(".")
        );
    }

    #[test]
    fn resolved_override_root_persists_camera_id_across_reload() {
        let base = temp_root("override");
        let flag_root = base.join("flag-root");
        let env_root = base.join("env-root");
        let platform = base.join("platform");

        for root in [&flag_root, &env_root] {
            let store = Store::new(root);
            let settings = Settings {
                camera_id: Some("cam-42".into()),
                ..Settings::default()
            };
            store.save_settings(&settings).expect("save settings");
        }

        let flag_resolved = resolve_with(Some(&flag_root), Some(env_root.as_os_str()), &platform);
        assert_eq!(flag_resolved, flag_root);
        let loaded = Store::new(&flag_resolved).load_settings();
        assert_eq!(loaded.warning(), None);
        assert_eq!(loaded.settings().camera_id.as_deref(), Some("cam-42"));

        let env_resolved = resolve_with(None, Some(env_root.as_os_str()), &platform);
        assert_eq!(env_resolved, env_root);
        let loaded = Store::new(&env_resolved).load_settings();
        assert_eq!(loaded.settings().camera_id.as_deref(), Some("cam-42"));

        let default_root = resolve_with(None, None, &platform);
        assert_eq!(default_root, platform.join("dixi"));
        assert_eq!(
            Store::new(&default_root)
                .load_settings()
                .settings()
                .camera_id,
            None
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
