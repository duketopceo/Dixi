//! ONNX Runtime session management for the embedded vision models.
//!
//! One process-wide environment is created lazily and shared by every
//! [`Runtime`]. Sessions are created on demand, verified against the embedded
//! manifest, and warmed up with a zero-tensor inference before first use.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

use dixi_core::settings::ExecutionProvider;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::models::{ModelEntry, ModelError, ModelId, ModelManifest, verify_embedded_models};

/// Concrete execution provider backing loaded sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResolvedProvider {
    /// ONNX Runtime CPU execution provider.
    Cpu,
    /// Apple CoreML execution provider.
    Coreml,
}

impl ResolvedProvider {
    /// Stable lowercase name used in logs and JSON output.
    pub const fn as_str(self) -> &'static str {
        match self {
            ResolvedProvider::Cpu => "cpu",
            ResolvedProvider::Coreml => "coreml",
        }
    }
}

impl fmt::Display for ResolvedProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Error returned when an execution provider name is not recognized.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown execution provider {value:?}; expected one of: auto, cpu, coreml")]
pub struct ProviderParseError {
    /// Original rejected value.
    pub value: String,
}

/// Parses a CLI or settings execution provider name.
pub fn parse_provider(value: &str) -> Result<ExecutionProvider, ProviderParseError> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Ok(ExecutionProvider::Auto),
        "cpu" => Ok(ExecutionProvider::Cpu),
        "coreml" => Ok(ExecutionProvider::Coreml),
        _ => Err(ProviderParseError {
            value: value.to_string(),
        }),
    }
}

/// Model output extracted into owned memory.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelOutput {
    /// Output tensor dimensions.
    pub shape: Vec<usize>,
    /// Output tensor values in row-major order.
    pub data: Vec<f32>,
}

/// Result of a zero-tensor warmup inference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WarmupReport {
    /// Model that was warmed up.
    pub model: ModelId,
    /// Provider that actually ran the session.
    pub provider: ResolvedProvider,
    /// Warmup wall time in microseconds.
    pub elapsed_us: u64,
}

/// Runtime failures raised while loading or running a model.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeError {
    /// Embedded manifest or asset verification failed.
    #[error(transparent)]
    Models(#[from] ModelError),
    /// The shared ONNX Runtime environment could not be created.
    #[error("onnx runtime environment initialization failed: {0}")]
    Environment(String),
    /// Session creation failed for a model.
    #[error("failed to create session for {model}: {reason}")]
    Session {
        /// Model being loaded.
        model: ModelId,
        /// Underlying runtime error text.
        reason: String,
    },
    /// The model did not declare exactly one input.
    #[error("model {model} expects 1 input, found {found}")]
    UnexpectedInputs {
        /// Model with an unexpected input count.
        model: ModelId,
        /// Number of declared inputs.
        found: usize,
    },
    /// Input slice length differs from the model's fixed input shape.
    #[error("input to {model} has {actual} values; expected {expected}")]
    InputSize {
        /// Model being run.
        model: ModelId,
        /// Required number of values.
        expected: usize,
        /// Supplied number of values.
        actual: usize,
    },
    /// Input tensor construction failed.
    #[error("failed to build input tensor for {model}: {reason}")]
    Tensor {
        /// Model being run.
        model: ModelId,
        /// Underlying runtime error text.
        reason: String,
    },
    /// Session lock was poisoned by a previous panic.
    #[error("session lock for {model} is poisoned")]
    SessionLock {
        /// Model whose lock is poisoned.
        model: ModelId,
    },
    /// Inference failed.
    #[error("inference failed for {model}: {reason}")]
    Inference {
        /// Model being run.
        model: ModelId,
        /// Underlying runtime error text.
        reason: String,
    },
    /// An output tensor could not be read as `f32`.
    #[error("failed to read output {output} for {model}: {reason}")]
    Output {
        /// Model being run.
        model: ModelId,
        /// Output tensor name.
        output: String,
        /// Underlying extraction error text.
        reason: String,
    },
}

/// A loaded and warmed ONNX session for one embedded model.
pub struct LoadedModel {
    model: ModelId,
    provider: ResolvedProvider,
    input_shape: Vec<usize>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    session: Mutex<Session>,
    warmup_report: OnceLock<WarmupReport>,
}

impl LoadedModel {
    /// Model identifier.
    pub fn model(&self) -> ModelId {
        self.model
    }

    /// Provider that actually runs this session.
    pub fn provider(&self) -> ResolvedProvider {
        self.provider
    }

    /// Fixed input shape recorded in the manifest.
    pub fn input_shape(&self) -> &[usize] {
        &self.input_shape
    }

    /// Number of `f32` values required by [`LoadedModel::run`].
    pub fn input_len(&self) -> usize {
        self.input_shape.iter().product()
    }

    /// ONNX input names reported by the session.
    pub fn inputs(&self) -> &[String] {
        &self.inputs
    }

    /// ONNX output names reported by the session.
    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }

    /// Report from the load-time warmup inference.
    pub fn warmup_report(&self) -> Option<WarmupReport> {
        self.warmup_report.get().cloned()
    }

    /// Runs a zero-tensor inference, logs elapsed time, and stores the report.
    pub fn warmup(&self) -> Result<WarmupReport, RuntimeError> {
        let input = vec![0.0_f32; self.input_len()];
        let started = std::time::Instant::now();
        let _ = self.run(&input)?;
        let elapsed = started.elapsed();
        let elapsed_us = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
        let report = WarmupReport {
            model: self.model,
            provider: self.provider,
            elapsed_us,
        };
        let _ = self.warmup_report.set(report.clone());
        info!(
            model = %self.model,
            provider = self.provider.as_str(),
            elapsed_us,
            "model warmup completed"
        );
        Ok(report)
    }

    /// Runs one inference with a flat `f32` input matching [`LoadedModel::input_shape`].
    pub fn run(&self, input: &[f32]) -> Result<BTreeMap<String, ModelOutput>, RuntimeError> {
        let expected = self.input_len();
        if input.len() != expected {
            return Err(RuntimeError::InputSize {
                model: self.model,
                expected,
                actual: input.len(),
            });
        }
        let tensor = Tensor::<f32>::from_array((self.input_shape.clone(), input.to_vec()))
            .map_err(|error| RuntimeError::Tensor {
                model: self.model,
                reason: error.to_string(),
            })?;
        let mut session = self
            .session
            .lock()
            .map_err(|_| RuntimeError::SessionLock { model: self.model })?;
        let outputs =
            session
                .run(ort::inputs![tensor])
                .map_err(|error| RuntimeError::Inference {
                    model: self.model,
                    reason: error.to_string(),
                })?;
        let mut results = BTreeMap::new();
        for (name, value) in outputs.iter() {
            let (shape, data) =
                value
                    .try_extract_tensor::<f32>()
                    .map_err(|error| RuntimeError::Output {
                        model: self.model,
                        output: name.to_string(),
                        reason: error.to_string(),
                    })?;
            let mut dims = Vec::with_capacity(shape.len());
            for &dim in shape.iter() {
                let converted = usize::try_from(dim).map_err(|_| RuntimeError::Output {
                    model: self.model,
                    output: name.to_string(),
                    reason: format!("negative output dimension {dim}"),
                })?;
                dims.push(converted);
            }
            results.insert(
                name.to_string(),
                ModelOutput {
                    shape: dims,
                    data: data.to_vec(),
                },
            );
        }
        Ok(results)
    }
}

struct RuntimeState {
    active: ResolvedProvider,
    sessions: HashMap<ModelId, Arc<LoadedModel>>,
}

/// ONNX Runtime wrapper owning the embedded manifest and lazy model sessions.
pub struct Runtime {
    environment: &'static Environment,
    requested: ExecutionProvider,
    manifest: ModelManifest,
    state: Mutex<RuntimeState>,
}

impl Runtime {
    /// Verifies embedded models, obtains the shared environment, and creates an empty runtime.
    pub fn new(requested: ExecutionProvider) -> Result<Self, RuntimeError> {
        let manifest = verify_embedded_models()?;
        let environment = shared_environment()?;
        let active = resolve_initial_provider(requested);
        Ok(Self {
            environment,
            requested,
            manifest,
            state: Mutex::new(RuntimeState {
                active,
                sessions: HashMap::new(),
            }),
        })
    }

    /// Provider preference passed to [`Runtime::new`].
    pub fn requested_provider(&self) -> ExecutionProvider {
        self.requested
    }

    /// Provider currently used for new sessions.
    pub fn provider(&self) -> ResolvedProvider {
        self.lock_state().active
    }

    /// Verified manifest backing this runtime.
    pub fn manifest(&self) -> &ModelManifest {
        &self.manifest
    }

    /// Loads and warms a model on first use, returning the cached session afterward.
    pub fn load(&self, id: ModelId) -> Result<Arc<LoadedModel>, RuntimeError> {
        let mut state = self.lock_state();
        if let Some(model) = state.sessions.get(&id) {
            return Ok(Arc::clone(model));
        }
        let entry: ModelEntry = self
            .manifest
            .entry(id)
            .cloned()
            .ok_or_else(|| ModelError::MissingModels { missing: vec![id] })?;
        let desired = state.active;
        let (loaded, used) = run_with_fallback(id, desired, |provider| {
            self.build_loaded(id, entry.input_shape.clone(), provider)
        })?;
        if used != desired {
            state.active = used;
        }
        let loaded = Arc::new(loaded);
        state.sessions.insert(id, Arc::clone(&loaded));
        Ok(loaded)
    }

    /// Loads and warms every embedded model, returning the warmup reports.
    pub fn warmup_all(&self) -> Result<Vec<WarmupReport>, RuntimeError> {
        let mut reports = Vec::with_capacity(ModelId::ALL.len());
        for id in ModelId::ALL {
            let model = self.load(id)?;
            if let Some(report) = model.warmup_report() {
                reports.push(report);
            }
        }
        Ok(reports)
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, RuntimeState> {
        self.state.lock().unwrap_or_else(|poisoned| {
            warn!("runtime state lock was poisoned; recovering state");
            poisoned.into_inner()
        })
    }

    fn build_loaded(
        &self,
        id: ModelId,
        input_shape: Vec<usize>,
        desired: ResolvedProvider,
    ) -> Result<LoadedModel, RuntimeError> {
        let session = self.commit_session(id, desired)?;
        let inputs: Vec<String> = session
            .inputs()
            .iter()
            .map(|outlet| outlet.name().to_string())
            .collect();
        let outputs: Vec<String> = session
            .outputs()
            .iter()
            .map(|outlet| outlet.name().to_string())
            .collect();
        if inputs.len() != 1 {
            return Err(RuntimeError::UnexpectedInputs {
                model: id,
                found: inputs.len(),
            });
        }
        let loaded = LoadedModel {
            model: id,
            provider: desired,
            input_shape,
            inputs,
            outputs,
            session: Mutex::new(session),
            warmup_report: OnceLock::new(),
        };
        loaded.warmup()?;
        Ok(loaded)
    }

    fn commit_session(
        &self,
        id: ModelId,
        provider: ResolvedProvider,
    ) -> Result<Session, RuntimeError> {
        let builder =
            Session::builder(self.environment).map_err(|error| RuntimeError::Session {
                model: id,
                reason: error.to_string(),
            })?;
        let mut builder = match provider {
            ResolvedProvider::Cpu => builder,
            ResolvedProvider::Coreml => coreml_builder(builder, id)?,
        };
        builder
            .commit_from_memory(id.bytes())
            .map_err(|error| RuntimeError::Session {
                model: id,
                reason: error.to_string(),
            })
    }
}

#[cfg(target_os = "macos")]
fn coreml_builder(
    builder: ort::session::builder::SessionBuilder,
    id: ModelId,
) -> Result<ort::session::builder::SessionBuilder, RuntimeError> {
    builder
        .with_execution_providers([ort::ep::CoreML::default().build()])
        .map_err(|error| RuntimeError::Session {
            model: id,
            reason: error.to_string(),
        })
}

#[cfg(not(target_os = "macos"))]
fn coreml_builder(
    _builder: ort::session::builder::SessionBuilder,
    id: ModelId,
) -> Result<ort::session::builder::SessionBuilder, RuntimeError> {
    Err(RuntimeError::Session {
        model: id,
        reason: "CoreML is unavailable on this platform".to_string(),
    })
}

fn shared_environment() -> Result<&'static Environment, RuntimeError> {
    static ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENVIRONMENT
        .get_or_init(|| {
            ort::init()
                .with_name("dixi")
                .with_telemetry(false)
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|reason| RuntimeError::Environment(reason.clone()))
}

fn resolve_initial_provider(requested: ExecutionProvider) -> ResolvedProvider {
    let coreml_supported = cfg!(target_os = "macos");
    match requested {
        ExecutionProvider::Cpu => ResolvedProvider::Cpu,
        ExecutionProvider::Auto if coreml_supported => ResolvedProvider::Coreml,
        ExecutionProvider::Auto => ResolvedProvider::Cpu,
        ExecutionProvider::Coreml if coreml_supported => ResolvedProvider::Coreml,
        ExecutionProvider::Coreml => {
            warn!("CoreML is unavailable on this platform; falling back to cpu");
            ResolvedProvider::Cpu
        }
    }
}

fn run_with_fallback<T>(
    model: ModelId,
    desired: ResolvedProvider,
    mut attempt: impl FnMut(ResolvedProvider) -> Result<T, RuntimeError>,
) -> Result<(T, ResolvedProvider), RuntimeError> {
    match attempt(desired) {
        Ok(value) => Ok((value, desired)),
        Err(error) if desired == ResolvedProvider::Coreml => {
            warn!(
                model = %model,
                error = %error,
                "coreml session failed; falling back to cpu"
            );
            attempt(ResolvedProvider::Cpu).map(|value| (value, ResolvedProvider::Cpu))
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_failure(model: ModelId) -> RuntimeError {
        RuntimeError::Session {
            model,
            reason: "provider unavailable".to_string(),
        }
    }

    #[test]
    fn coreml_failure_falls_back_to_cpu() {
        let mut calls = Vec::new();
        let result = run_with_fallback(
            ModelId::FaceDetection,
            ResolvedProvider::Coreml,
            |provider| {
                calls.push(provider);
                if provider == ResolvedProvider::Coreml {
                    Err(fake_failure(ModelId::FaceDetection))
                } else {
                    Ok(7_u32)
                }
            },
        );
        match result {
            Ok((value, used)) => {
                assert_eq!(value, 7);
                assert_eq!(used, ResolvedProvider::Cpu);
            }
            Err(error) => panic!("fallback should succeed, got {error}"),
        }
        assert_eq!(calls, vec![ResolvedProvider::Coreml, ResolvedProvider::Cpu]);
    }

    #[test]
    fn cpu_failure_is_not_retried() {
        let mut calls = 0;
        let result: Result<(u32, ResolvedProvider), RuntimeError> =
            run_with_fallback(ModelId::FaceDetection, ResolvedProvider::Cpu, |_| {
                calls += 1;
                Err(fake_failure(ModelId::FaceDetection))
            });
        assert!(result.is_err());
        assert_eq!(calls, 1);
    }

    #[test]
    fn cpu_preference_resolves_to_cpu_everywhere() {
        assert_eq!(
            resolve_initial_provider(ExecutionProvider::Cpu),
            ResolvedProvider::Cpu
        );
    }

    #[test]
    fn provider_names_parse_with_trimming_and_case_folding() {
        assert_eq!(parse_provider("cpu"), Ok(ExecutionProvider::Cpu));
        assert_eq!(parse_provider(" AUTO "), Ok(ExecutionProvider::Auto));
        assert_eq!(parse_provider("CoreML"), Ok(ExecutionProvider::Coreml));
        let error = parse_provider("rocm");
        assert!(matches!(error, Err(ProviderParseError { ref value }) if value == "rocm"));
    }
}
