//! Environment diagnosis for `dixi doctor`.

use std::path::Path;
use std::process::Command;

use dixi_core::settings::Settings;
use dixi_vision::{CameraBackend, NokhwaBackend, verify_embedded_models};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub name: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub ok: bool,
    pub checks: Vec<DoctorCheck>,
}

/// Runs one model verification check and converts it into a doctor result.
pub fn model_check_result(result: &Result<dixi_vision::ModelManifest, String>) -> DoctorCheck {
    match result {
        Ok(manifest) => DoctorCheck {
            name: "models".into(),
            status: "ok".into(),
            detail: format!("{} embedded models verified", manifest.models.len()),
        },
        Err(error) => DoctorCheck {
            name: "models".into(),
            status: "error".into(),
            detail: error.clone(),
        },
    }
}

pub fn doctor(config_root: &Path, settings: &Settings) -> DoctorReport {
    let mut checks = vec![toolchain_check(), config_check(config_root), camera_check()];
    checks.push(monitors_check());
    let model_result = verify_embedded_models().map_err(|err| err.to_string());
    checks.push(model_check_result(&model_result));
    checks.push(DoctorCheck {
        name: "provider".into(),
        status: "ok".into(),
        detail: format!(
            "requested {:?}; configured execution provider is resolved at runtime",
            settings.execution_provider
        ),
    });
    checks.push(DoctorCheck {
        name: "rune_revision".into(),
        status: "ok".into(),
        detail: dixi_vision::RUNE_REVISION.into(),
    });
    let ok = !checks.iter().any(|check| check.status == "error");
    DoctorReport { ok, checks }
}

fn toolchain_check() -> DoctorCheck {
    match Command::new("rustc").arg("--version").output() {
        Ok(output) if output.status.success() => DoctorCheck {
            name: "toolchain".into(),
            status: "ok".into(),
            detail: String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        },
        Ok(output) => DoctorCheck {
            name: "toolchain".into(),
            status: "error".into(),
            detail: format!("rustc exited with {}", output.status),
        },
        Err(err) => DoctorCheck {
            name: "toolchain".into(),
            status: "unavailable".into(),
            detail: format!("rustc not found: {err}"),
        },
    }
}

fn config_check(root: &Path) -> DoctorCheck {
    if root.exists() {
        DoctorCheck {
            name: "config".into(),
            status: "ok".into(),
            detail: root.display().to_string(),
        }
    } else {
        DoctorCheck {
            name: "config".into(),
            status: "ok".into(),
            detail: format!("{} (created on first save)", root.display()),
        }
    }
}

fn camera_check() -> DoctorCheck {
    match NokhwaBackend.list() {
        Ok(cameras) if cameras.is_empty() => DoctorCheck {
            name: "cameras".into(),
            status: "unavailable".into(),
            detail: "no cameras found".into(),
        },
        Ok(cameras) => DoctorCheck {
            name: "cameras".into(),
            status: "ok".into(),
            detail: format!("{} camera(s) found", cameras.len()),
        },
        Err(err) => DoctorCheck {
            name: "cameras".into(),
            status: "unavailable".into(),
            detail: err.to_string(),
        },
    }
}

fn monitors_check() -> DoctorCheck {
    let monitors = dixi_app::platform_monitors();
    if monitors.is_empty() {
        DoctorCheck {
            name: "monitors".into(),
            status: "unavailable".into(),
            detail: "no displays reported".into(),
        }
    } else {
        DoctorCheck {
            name: "monitors".into(),
            status: "ok".into(),
            detail: format!("{} display(s) found", monitors.len()),
        }
    }
}

pub fn render(report: &DoctorReport, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".into());
    }
    let lines = report
        .checks
        .iter()
        .map(|check| format!("{:<14} {:<12} {}", check.name, check.status, check.detail))
        .collect::<Vec<_>>();
    lines.join("\n")
}
