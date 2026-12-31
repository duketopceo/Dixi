//! `dixi models verify` and model hash checks.

use dixi_vision::ModelManifest;

/// JSON shape for `models verify`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModelReport {
    pub ok: bool,
    pub models: Vec<ModelEntryReport>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModelEntryReport {
    pub id: String,
    pub file: String,
    pub sha256: String,
}

pub fn report_from_manifest(manifest: &ModelManifest) -> ModelReport {
    ModelReport {
        ok: true,
        models: manifest
            .models
            .iter()
            .map(|entry| ModelEntryReport {
                id: entry.id.as_str().to_owned(),
                file: entry.file.clone(),
                sha256: entry.sha256.clone(),
            })
            .collect(),
        error: None,
    }
}

pub fn report_from_error(err: &str) -> ModelReport {
    ModelReport {
        ok: false,
        models: Vec::new(),
        error: Some(err.to_owned()),
    }
}

pub fn render(report: &ModelReport, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".into());
    }
    if let Some(error) = &report.error {
        return format!("models: verification failed: {error}");
    }
    report
        .models
        .iter()
        .map(|model| format!("ok\t{}\t{}\t{}", model.id, model.file, model.sha256))
        .collect::<Vec<_>>()
        .join("\n")
}
