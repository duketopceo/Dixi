use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use dixi_core::calibration::{PROJECTOR_TARGETS, SavedCalibration};
use dixi_core::homography::PointPair;
use dixi_core::settings::{ExecutionProvider, LogFormat, LogLevel, Settings, SettingsError};
use dixi_core::store::{
    CALIBRATION_FILE, CALIBRATION_SCHEMA_VERSION, CalibrationFile, CalibrationFileError,
    CalibrationLoad, SETTINGS_FILE, SettingsLoad, Store, StoreError,
};

const CAMERA_CORNERS: [[f64; 2]; 4] = [[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]];

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(name: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "dixi-store-{name}-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn saved_calibration() -> SavedCalibration {
    let h = dixi_core::homography::compute_homography(&CAMERA_CORNERS, &PROJECTOR_TARGETS)
        .expect("homography");
    let points = CAMERA_CORNERS
        .iter()
        .zip(PROJECTOR_TARGETS)
        .map(|(camera, projector)| PointPair {
            camera: *camera,
            projector,
        })
        .collect();
    SavedCalibration {
        points,
        homography: h,
    }
}

fn calibration_record() -> CalibrationFile {
    let mut hashes = BTreeMap::new();
    hashes.insert("hand_landmark".to_string(), "abc123".to_string());
    CalibrationFile::from_saved(
        &saved_calibration(),
        Some("cam-1".into()),
        Some("mon-1".into()),
        hashes,
        1_767_000_000,
    )
    .expect("record")
}

fn custom_settings() -> Settings {
    Settings {
        camera_id: Some("cam-123".into()),
        monitor_id: Some("mon-2".into()),
        fps_cap: 24,
        execution_provider: ExecutionProvider::Coreml,
        log_level: LogLevel::Debug,
        log_format: LogFormat::Json,
        log_file: Some(PathBuf::from("/tmp/dixi.log")),
        face_tracking: false,
        face_overlay: true,
    }
}

#[test]
fn empty_directory_loads_defaults_without_creating_files() {
    let dir = TestDir::new("empty");
    let store = Store::new(dir.path());

    let settings_load = store.load_settings();
    assert_eq!(
        settings_load,
        SettingsLoad::Defaulted {
            settings: Settings::default(),
            warning: None
        }
    );
    assert_eq!(settings_load.warning(), None);
    assert_eq!(settings_load.settings().camera_id, None);

    let calibration_load = store.load_calibration();
    assert_eq!(calibration_load, CalibrationLoad::Absent);
    assert!(calibration_load.is_absent());
    assert!(calibration_load.calibration().is_none());
    assert_eq!(calibration_load.warning(), None);

    assert!(!store.settings_path().exists());
    assert!(!store.calibration_path().exists());
}

#[test]
fn settings_save_then_reload_returns_identical_values() {
    let dir = TestDir::new("settings-roundtrip");
    let store = Store::new(dir.path());
    let settings = custom_settings();

    store.save_settings(&settings).expect("save settings");
    assert!(dir.join(SETTINGS_FILE).exists());
    let text = fs::read_to_string(store.settings_path()).expect("read toml");
    assert!(text.contains("camera_id = \"cam-123\""), "{text}");
    assert!(text.contains("fps_cap = 24"), "{text}");
    assert!(text.contains("log_format = \"json\""), "{text}");

    let loaded = store.load_settings();
    assert_eq!(loaded.warning(), None);
    assert!(matches!(loaded, SettingsLoad::Loaded(_)));
    assert_eq!(loaded.settings(), &settings);
    assert_eq!(loaded.clone().into_settings(), settings);
}

#[test]
fn settings_missing_fields_use_defaults_and_unknown_fields_are_ignored() {
    let dir = TestDir::new("settings-partial");
    let store = Store::new(dir.path());
    fs::write(
        store.settings_path(),
        "camera_id = \"cam-9\"\nfuture_key = 42\n",
    )
    .expect("write partial settings");

    let loaded = store.load_settings();
    assert_eq!(loaded.warning(), None);
    let settings = loaded.settings();
    assert_eq!(settings.camera_id.as_deref(), Some("cam-9"));
    assert_eq!(settings.fps_cap, Settings::default().fps_cap);
    assert_eq!(settings.execution_provider, ExecutionProvider::Auto);
    assert_eq!(settings.log_level, LogLevel::Info);
    assert!(settings.face_tracking);
    assert!(!settings.face_overlay);
}

#[test]
fn invalid_settings_fall_back_to_defaults_with_warning() {
    let dir = TestDir::new("settings-invalid");
    let store = Store::new(dir.path());

    fs::write(store.settings_path(), "fps_cap = 0\n").expect("write out of range");
    let loaded = store.load_settings();
    match loaded {
        SettingsLoad::Defaulted { settings, warning } => {
            assert_eq!(settings, Settings::default());
            let warning = warning.expect("warning");
            assert!(warning.contains("fps_cap"), "{warning}");
        }
        SettingsLoad::Loaded(_) => panic!("expected defaults"),
    }

    fs::write(store.settings_path(), "not = [valid toml\n").expect("write broken toml");
    let loaded = store.load_settings();
    match loaded {
        SettingsLoad::Defaulted { settings, warning } => {
            assert_eq!(settings, Settings::default());
            let warning = warning.expect("warning");
            assert!(warning.contains("settings.toml"), "{warning}");
        }
        SettingsLoad::Loaded(_) => panic!("expected defaults"),
    }

    fs::write(store.settings_path(), "fps_cap = \"fast\"\n").expect("write wrong type");
    let loaded = store.load_settings();
    assert!(loaded.warning().is_some());

    let bad = Settings {
        fps_cap: 0,
        ..Settings::default()
    };
    let err = store
        .save_settings(&bad)
        .expect_err("save rejects bad settings");
    assert!(matches!(err, StoreError::InvalidSettings(SettingsError(_))));

    let empty_camera = Settings {
        camera_id: Some(String::new()),
        ..Settings::default()
    };
    assert!(store.save_settings(&empty_camera).is_err());
}

#[test]
fn invalid_settings_are_quarantined_and_defaults_are_rewritten() {
    let dir = TestDir::new("settings-repair");
    let store = Store::new(dir.path());
    fs::write(store.settings_path(), "fps_cap = 0\n").expect("write out of range");

    let loaded = store.load_settings();
    let SettingsLoad::Defaulted { settings, warning } = loaded else {
        panic!("invalid settings must load defaults");
    };
    assert_eq!(settings, Settings::default());
    let warning = warning.expect("repair warning");
    assert!(warning.contains("quarantined"), "{warning}");

    let reloaded = store.load_settings();
    assert!(matches!(&reloaded, SettingsLoad::Loaded(value) if value == &Settings::default()));
    assert_eq!(reloaded.warning(), None);
    assert!(store.settings_path().exists());

    let quarantined: Vec<PathBuf> = fs::read_dir(dir.path())
        .expect("read config root")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("settings.toml.corrupt-"))
        })
        .collect();
    assert_eq!(quarantined.len(), 1);
    assert_eq!(
        fs::read_to_string(&quarantined[0]).expect("read quarantine"),
        "fps_cap = 0\n"
    );
}

#[test]
fn calibration_round_trip_preserves_points_homography_and_camera_id() {
    let dir = TestDir::new("calibration-roundtrip");
    let store = Store::new(dir.path());
    let record = calibration_record();
    assert!(record.reprojection_error.is_finite());
    assert!(record.reprojection_error < 1e-9);
    assert_eq!(record.version, CALIBRATION_SCHEMA_VERSION);

    store.save_calibration(&record).expect("save calibration");
    assert!(dir.join(CALIBRATION_FILE).exists());
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(store.calibration_path()).expect("read json"))
            .expect("valid json");
    assert_eq!(raw["version"], 1);
    assert_eq!(raw["camera_id"], "cam-1");

    let loaded = store.load_calibration();
    assert_eq!(loaded.warning(), None);
    let back = loaded.calibration().expect("loaded");
    assert_eq!(back, &record);
    assert_eq!(back.points, record.points);
    assert_eq!(back.homography, record.homography);
    assert_eq!(back.reprojection_error, record.reprojection_error);
    assert_eq!(back.camera_id.as_deref(), Some("cam-1"));
    assert_eq!(back.monitor_id.as_deref(), Some("mon-1"));
    assert_eq!(
        back.model_hashes.get("hand_landmark").map(String::as_str),
        Some("abc123")
    );
    assert_eq!(back.timestamp, 1_767_000_000);
    assert_eq!(back.validate().ok(), Some(()));
    assert_eq!(back.saved_calibration(), saved_calibration());
}

#[test]
fn corrupt_json_is_quarantined_and_load_reports_absent() {
    let dir = TestDir::new("corrupt-json");
    let store = Store::new(dir.path());
    let garbage = b"{not valid json";
    fs::write(store.calibration_path(), garbage).expect("write corrupt");

    let loaded = store.load_calibration();
    let CalibrationLoad::Quarantined { path, reason } = &loaded else {
        panic!("expected quarantine, got {loaded:?}");
    };
    assert!(loaded.is_absent());
    assert!(loaded.calibration().is_none());
    let warning = loaded.warning().expect("warning");
    assert!(warning.contains("invalid calibration"), "{warning}");
    assert!(reason.contains("invalid JSON"), "{reason}");
    assert!(!store.calibration_path().exists());
    assert_eq!(fs::read(path).expect("quarantine bytes"), garbage);
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    assert!(
        file_name.starts_with("calibration.json.corrupt-"),
        "{file_name}"
    );
    let timestamp_part = file_name.trim_start_matches("calibration.json.corrupt-");
    assert!(
        timestamp_part.bytes().all(|b| b.is_ascii_digit()),
        "{file_name}"
    );

    assert_eq!(store.load_calibration(), CalibrationLoad::Absent);
}

#[test]
fn nan_in_stored_coordinate_is_rejected_and_quarantined() {
    let dir = TestDir::new("nan");
    let store = Store::new(dir.path());
    let record = calibration_record();

    let compact = serde_json::to_string(&record).expect("compact json");
    assert!(compact.contains("\"camera\":[0.1,0.1]"), "{compact}");

    // JSON has no NaN literal. serde_json writes NaN as null, which must fail typed loading.
    let nulled = compact.replacen("\"camera\":[0.1,0.1]", "\"camera\":[null,0.1]", 1);
    fs::write(store.calibration_path(), &nulled).expect("write nulled");
    let loaded = store.load_calibration();
    assert!(
        matches!(loaded, CalibrationLoad::Quarantined { .. }),
        "expected quarantine, got {loaded:?}"
    );
    assert!(loaded.is_absent());

    // A nonstandard NaN token is invalid JSON and is quarantined too.
    let nan_token = compact.replacen("\"camera\":[0.1,0.1]", "\"camera\":[NaN,0.1]", 1);
    fs::write(store.calibration_path(), &nan_token).expect("write NaN token");
    let loaded = store.load_calibration();
    assert!(
        matches!(loaded, CalibrationLoad::Quarantined { .. }),
        "expected quarantine, got {loaded:?}"
    );
    assert!(loaded.calibration().is_none());

    // Null inside the homography is rejected the same way.
    let mut value: serde_json::Value = serde_json::from_str(&compact).expect("value");
    value["homography"][0] = serde_json::Value::Null;
    fs::write(
        store.calibration_path(),
        serde_json::to_string(&value).expect("serialize"),
    )
    .expect("write null homography");
    let loaded = store.load_calibration();
    assert!(matches!(loaded, CalibrationLoad::Quarantined { .. }));
    assert!(loaded.is_absent());
}

#[test]
fn out_of_range_coordinate_and_wrong_arity_are_quarantined() {
    let dir = TestDir::new("validation");
    let store = Store::new(dir.path());
    let compact = serde_json::to_string(&calibration_record()).expect("compact json");

    let out_of_range = compact.replacen("\"camera\":[0.1,0.1]", "\"camera\":[1.5,0.1]", 1);
    fs::write(store.calibration_path(), &out_of_range).expect("write out of range");
    let loaded = store.load_calibration();
    let CalibrationLoad::Quarantined { reason, .. } = &loaded else {
        panic!("expected quarantine, got {loaded:?}");
    };
    assert!(reason.contains("validation failed"), "{reason}");
    assert!(reason.contains("outside"), "{reason}");
    assert!(loaded.is_absent());

    let mut value: serde_json::Value = serde_json::from_str(&compact).expect("value");
    value["points"].as_array_mut().expect("points").pop();
    fs::write(
        store.calibration_path(),
        serde_json::to_string(&value).expect("serialize"),
    )
    .expect("write wrong arity");
    let loaded = store.load_calibration();
    let CalibrationLoad::Quarantined { reason, .. } = &loaded else {
        panic!("expected quarantine, got {loaded:?}");
    };
    assert!(reason.contains("expected 4 calibration points"), "{reason}");

    // A stored reprojection error that no longer matches the points is invalid.
    let mut value: serde_json::Value = serde_json::from_str(&compact).expect("value");
    value["reprojection_error"] = serde_json::json!(0.5);
    fs::write(
        store.calibration_path(),
        serde_json::to_string(&value).expect("serialize"),
    )
    .expect("write mismatched error");
    let loaded = store.load_calibration();
    let CalibrationLoad::Quarantined { reason, .. } = &loaded else {
        panic!("expected quarantine, got {loaded:?}");
    };
    assert!(reason.contains("reprojection error mismatch"), "{reason}");
}

#[test]
fn future_schema_version_is_refused_with_warning_and_left_untouched() {
    let dir = TestDir::new("future-version");
    let store = Store::new(dir.path());
    let mut value = serde_json::to_value(calibration_record()).expect("value");
    value["version"] = serde_json::json!(2);
    let future_bytes = serde_json::to_vec_pretty(&value).expect("serialize");
    fs::write(store.calibration_path(), &future_bytes).expect("write future version");

    let loaded = store.load_calibration();
    let CalibrationLoad::UnsupportedVersion {
        path,
        found,
        supported,
    } = &loaded
    else {
        panic!("expected unsupported version, got {loaded:?}");
    };
    assert_eq!(path, &store.calibration_path());
    assert_eq!(*found, 2);
    assert_eq!(*supported, CALIBRATION_SCHEMA_VERSION);
    assert!(loaded.is_absent());
    assert!(loaded.calibration().is_none());
    let warning = loaded.warning().expect("warning");
    assert!(warning.contains("schema version 2"), "{warning}");
    assert!(warning.contains("supports version 1"), "{warning}");
    assert_eq!(
        fs::read(store.calibration_path()).expect("untouched file"),
        future_bytes
    );
    let entries: Vec<_> = fs::read_dir(dir.path())
        .expect("entries")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec![CALIBRATION_FILE.to_string()]);

    // A future version with an entirely different shape is still refused, not quarantined.
    let newer_shape = br#"{"version": 3, "totally": "different"}"#;
    fs::write(store.calibration_path(), newer_shape).expect("write newer shape");
    let loaded = store.load_calibration();
    let CalibrationLoad::UnsupportedVersion {
        found, supported, ..
    } = &loaded
    else {
        panic!("expected unsupported version, got {loaded:?}");
    };
    assert_eq!((*found, *supported), (3, 1));
    assert_eq!(
        fs::read(store.calibration_path()).expect("untouched"),
        newer_shape
    );
}

#[test]
fn missing_version_is_quarantined() {
    let dir = TestDir::new("missing-version");
    let store = Store::new(dir.path());
    fs::write(store.calibration_path(), br#"{"points": []}"#).expect("write");
    let loaded = store.load_calibration();
    let CalibrationLoad::Quarantined { reason, .. } = &loaded else {
        panic!("expected quarantine, got {loaded:?}");
    };
    assert!(reason.contains("version"), "{reason}");
    assert!(!store.calibration_path().exists());
}

#[test]
fn unknown_extra_fields_are_ignored() {
    let dir = TestDir::new("extra-fields");
    let store = Store::new(dir.path());
    let record = calibration_record();
    let mut value = serde_json::to_value(&record).expect("value");
    value["future_note"] = serde_json::json!({"nested": [1, 2, 3]});
    value["points"][0]["future_point_note"] = serde_json::json!("ignored");
    fs::write(
        store.calibration_path(),
        serde_json::to_vec_pretty(&value).expect("serialize"),
    )
    .expect("write extra fields");

    let loaded = store.load_calibration();
    assert_eq!(loaded.warning(), None);
    assert_eq!(loaded.calibration(), Some(&record));
}

#[test]
fn failed_write_leaves_previous_file_byte_identical() {
    let dir = TestDir::new("failed-write");
    let store = Store::new(dir.path());
    let record = calibration_record();
    store.save_calibration(&record).expect("initial save");
    let before = fs::read(store.calibration_path()).expect("read before");

    // Validation failure rejects before touching disk.
    let mut invalid = record.clone();
    invalid.points[0].camera[0] = f64::NAN;
    let err = store.save_calibration(&invalid).expect_err("invalid save");
    assert!(matches!(err, StoreError::InvalidCalibration(_)));
    assert_eq!(fs::read(store.calibration_path()).expect("after"), before);

    let mut future = record.clone();
    future.version = CALIBRATION_SCHEMA_VERSION + 1;
    let err = store.save_calibration(&future).expect_err("future save");
    assert!(matches!(
        err,
        StoreError::InvalidCalibration(CalibrationFileError::UnsupportedVersion { .. })
    ));
    assert_eq!(fs::read(store.calibration_path()).expect("after"), before);

    // An I/O failure while writing leaves the old file intact and removes the temp file.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut updated = record.clone();
        updated.timestamp += 1;
        updated.reprojection_error = record.reprojection_error;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555))
            .expect("make dir read-only");
        let result = store.save_calibration(&updated);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755))
            .expect("restore dir permissions");
        let err = result.expect_err("write into read-only dir must fail");
        assert!(matches!(err, StoreError::Io { .. }), "{err:?}");
        assert_eq!(fs::read(store.calibration_path()).expect("after"), before);
        let entries: Vec<_> = fs::read_dir(dir.path())
            .expect("entries")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![CALIBRATION_FILE.to_string()]);
    }
}

#[test]
fn save_rejects_invalid_calibration_without_creating_a_file() {
    let dir = TestDir::new("invalid-save");
    let store = Store::new(dir.path());

    let mut bad_homography = calibration_record();
    bad_homography.homography[0] = f64::INFINITY;
    let err = store
        .save_calibration(&bad_homography)
        .expect_err("non-finite homography");
    assert!(matches!(err, StoreError::InvalidCalibration(_)));
    assert!(!store.calibration_path().exists());

    let mut three_points = calibration_record();
    three_points.points.pop();
    let err = store
        .save_calibration(&three_points)
        .expect_err("wrong arity");
    assert!(matches!(err, StoreError::InvalidCalibration(_)));
    assert!(!store.calibration_path().exists());
}

#[test]
fn from_saved_rejects_invalid_calibrations() {
    let mut saved = saved_calibration();
    saved.points.pop();
    let err = CalibrationFile::from_saved(&saved, None, None, BTreeMap::new(), 0)
        .expect_err("wrong arity");
    assert!(matches!(
        err,
        CalibrationFileError::Invalid(dixi_core::calibration::CalibrationError::WrongPointCount {
            expected: 4,
            actual: 3
        })
    ));

    let mut saved = saved_calibration();
    saved.points[2].projector[0] = 1.4;
    let err = CalibrationFile::from_saved(&saved, None, None, BTreeMap::new(), 0)
        .expect_err("out of range");
    assert!(matches!(err, CalibrationFileError::Invalid(_)));
}

#[test]
fn roots_are_independent_and_camera_id_survives_reload() {
    let dir = TestDir::new("roots");
    let root_a = dir.join("root-a");
    let root_b = dir.join("root-b");
    let store_a = Store::new(&root_a);
    let store_b = Store::new(&root_b);

    store_a
        .save_settings(&Settings {
            camera_id: Some("cam-a".into()),
            ..Settings::default()
        })
        .expect("save a");
    store_b
        .save_settings(&Settings {
            camera_id: Some("cam-b".into()),
            ..Settings::default()
        })
        .expect("save b");
    store_a
        .save_calibration(&calibration_record())
        .expect("save calibration a");

    assert_eq!(
        Store::new(&root_a)
            .load_settings()
            .settings()
            .camera_id
            .as_deref(),
        Some("cam-a")
    );
    assert_eq!(
        Store::new(&root_b)
            .load_settings()
            .settings()
            .camera_id
            .as_deref(),
        Some("cam-b")
    );
    assert!(
        Store::new(&root_a)
            .load_calibration()
            .calibration()
            .is_some()
    );
    assert_eq!(
        Store::new(&root_b).load_calibration(),
        CalibrationLoad::Absent
    );
    assert_eq!(store_a.root(), root_a.as_path());
    assert_eq!(store_a.settings_path(), root_a.join(SETTINGS_FILE));
    assert_eq!(store_a.calibration_path(), root_a.join(CALIBRATION_FILE));
}
