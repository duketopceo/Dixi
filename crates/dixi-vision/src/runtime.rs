//! ONNX Runtime session management for the embedded vision models.
//!
//! One process-wide environment is created lazily and shared by every
//! [`Runtime`]. Sessions are created on demand, verified against the embedded
//! manifest, and warmed up with a zero-tensor inference before first use.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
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

impl RuntimeError {
    /// Whether a failed inference is worth retrying on a rebuilt session.
    #[must_use]
    pub const fn is_healable(&self) -> bool {
        matches!(
            self,
            RuntimeError::Inference { .. }
                | RuntimeError::Output { .. }
                | RuntimeError::SessionLock { .. }
        )
    }
}

struct SessionState {
    session: Session,
    provider: ResolvedProvider,
}

/// A loaded and warmed ONNX session for one embedded model.
pub struct LoadedModel {
    model: ModelId,
    environment: &'static Environment,
    input_shape: Vec<usize>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    state: Mutex<SessionState>,
    active_provider: Arc<Mutex<ResolvedProvider>>,
    warmup_report: OnceLock<WarmupReport>,
    rebuild_count: AtomicU64,
}

impl LoadedModel {
    /// Model identifier.
    pub fn model(&self) -> ModelId {
        self.model
    }

    /// Provider that actually runs this session.
    pub fn provider(&self) -> ResolvedProvider {
        self.lock_state().provider
    }

    /// Number of successful session rebuilds after load.
    pub fn rebuild_count(&self) -> u64 {
        self.rebuild_count.load(Ordering::Relaxed)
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
        self.warmup_impl(true)
    }

    fn warmup_impl(&self, heal: bool) -> Result<WarmupReport, RuntimeError> {
        let input = vec![0.0_f32; self.input_len()];
        let started = std::time::Instant::now();
        if heal {
            let _ = self.run(&input)?;
        } else {
            let _ = self.run_once(&input)?;
        }
        let elapsed = started.elapsed();
        let elapsed_us = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
        let provider = self.provider();
        let report = WarmupReport {
            model: self.model,
            provider,
            elapsed_us,
        };
        let _ = self.warmup_report.set(report.clone());
        info!(
            model = %self.model,
            provider = provider.as_str(),
            elapsed_us,
            "model warmup completed"
        );
        Ok(report)
    }

    /// Runs one inference with a flat `f32` input matching [`LoadedModel::input_shape`].
    ///
    /// A healable inference failure rebuilds the session once and retries.
    /// CoreML failures fall back to CPU after the CoreML retry fails.
    pub fn run(&self, input: &[f32]) -> Result<BTreeMap<String, ModelOutput>, RuntimeError> {
        let expected = self.input_len();
        if input.len() != expected {
            return Err(RuntimeError::InputSize {
                model: self.model,
                expected,
                actual: input.len(),
            });
        }
        match self.run_once(input) {
            Ok(outputs) => Ok(outputs),
            Err(error) if error.is_healable() => {
                warn!(
                    model = %self.model,
                    error = %error,
                    "inference failed; rebuilding session"
                );
                self.recover(input)
            }
            Err(error) => Err(error),
        }
    }

    fn recover(&self, input: &[f32]) -> Result<BTreeMap<String, ModelOutput>, RuntimeError> {
        let model_provider = self.provider();
        let shared_provider = *lock_provider(&self.active_provider);
        let current = if shared_provider == ResolvedProvider::Cpu {
            ResolvedProvider::Cpu
        } else {
            model_provider
        };
        recover_model(
            self.model,
            current,
            |provider| self.install_session(provider),
            || self.run_once(input),
        )
    }

    fn install_session(&self, provider: ResolvedProvider) -> Result<(), RuntimeError> {
        let session = commit_session(self.environment, self.model, provider)?;
        {
            let mut state = self.lock_state();
            state.session = session;
            state.provider = provider;
        }
        self.degrade_active(provider);
        let count = self.rebuild_count.fetch_add(1, Ordering::Relaxed) + 1;
        info!(
            model = %self.model,
            provider = provider.as_str(),
            rebuild = count,
            "model session rebuilt"
        );
        Ok(())
    }

    fn degrade_active(&self, provider: ResolvedProvider) {
        if provider != ResolvedProvider::Cpu {
            return;
        }
        let mut active = lock_provider(&self.active_provider);
        if *active != ResolvedProvider::Cpu {
            warn!("execution provider degraded to cpu for future sessions");
            *active = ResolvedProvider::Cpu;
        }
    }

    fn run_once(&self, input: &[f32]) -> Result<BTreeMap<String, ModelOutput>, RuntimeError> {
        if self.state.is_poisoned() {
            return Err(RuntimeError::SessionLock { model: self.model });
        }
        let tensor = Tensor::<f32>::from_array((self.input_shape.clone(), input.to_vec()))
            .map_err(|error| RuntimeError::Tensor {
                model: self.model,
                reason: error.to_string(),
            })?;
        let mut state = self.lock_state();
        let outputs =
            state
                .session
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

    fn lock_state(&self) -> std::sync::MutexGuard<'_, SessionState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => {
                warn!(model = %self.model, "session lock was poisoned; clearing poison");
                self.state.clear_poison();
                poisoned.into_inner()
            }
        }
    }
}

/// ONNX Runtime wrapper owning the embedded manifest and lazy model sessions.
pub struct Runtime {
    environment: &'static Environment,
    requested: ExecutionProvider,
    manifest: ModelManifest,
    active_provider: Arc<Mutex<ResolvedProvider>>,
    sessions: Mutex<HashMap<ModelId, Arc<LoadedModel>>>,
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
            active_provider: Arc::new(Mutex::new(active)),
            sessions: Mutex::new(HashMap::new()),
        })
    }

    /// Provider preference passed to [`Runtime::new`].
    pub fn requested_provider(&self) -> ExecutionProvider {
        self.requested
    }

    /// Provider currently used for new sessions.
    pub fn provider(&self) -> ResolvedProvider {
        *lock_provider(&self.active_provider)
    }

    /// Verified manifest backing this runtime.
    pub fn manifest(&self) -> &ModelManifest {
        &self.manifest
    }

    /// Loads and warms a model on first use, returning the cached session afterward.
    pub fn load(&self, id: ModelId) -> Result<Arc<LoadedModel>, RuntimeError> {
        let mut sessions = self.lock_sessions();
        if let Some(model) = sessions.get(&id) {
            return Ok(Arc::clone(model));
        }
        let entry: ModelEntry = self
            .manifest
            .entry(id)
            .cloned()
            .ok_or_else(|| ModelError::MissingModels { missing: vec![id] })?;
        let desired = self.provider();
        let (loaded, _used) = run_with_fallback(id, desired, |provider| {
            self.build_loaded(id, entry.input_shape.clone(), provider)
        })?;
        self.degrade_active(loaded.provider());
        let loaded = Arc::new(loaded);
        sessions.insert(id, Arc::clone(&loaded));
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

    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, HashMap<ModelId, Arc<LoadedModel>>> {
        self.sessions.lock().unwrap_or_else(|poisoned| {
            warn!("runtime session cache lock was poisoned; recovering cache");
            poisoned.into_inner()
        })
    }

    fn degrade_active(&self, provider: ResolvedProvider) {
        if provider != ResolvedProvider::Cpu {
            return;
        }
        let mut active = lock_provider(&self.active_provider);
        if *active != ResolvedProvider::Cpu {
            warn!("execution provider degraded to cpu for future sessions");
            *active = ResolvedProvider::Cpu;
        }
    }

    fn build_loaded(
        &self,
        id: ModelId,
        input_shape: Vec<usize>,
        desired: ResolvedProvider,
    ) -> Result<LoadedModel, RuntimeError> {
        let session = commit_session(self.environment, id, desired)?;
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
            environment: self.environment,
            input_shape,
            inputs,
            outputs,
            state: Mutex::new(SessionState {
                session,
                provider: desired,
            }),
            active_provider: Arc::clone(&self.active_provider),
            warmup_report: OnceLock::new(),
            rebuild_count: AtomicU64::new(0),
        };
        loaded.warmup_impl(false)?;
        Ok(loaded)
    }
}

fn commit_session(
    environment: &'static Environment,
    id: ModelId,
    provider: ResolvedProvider,
) -> Result<Session, RuntimeError> {
    let builder = Session::builder(environment).map_err(|error| RuntimeError::Session {
        model: id,
        reason: error.to_string(),
    })?;
    let mut builder = match provider {
        ResolvedProvider::Cpu => builder,
        ResolvedProvider::Coreml => coreml_builder(builder, id)?,
    };
    builder
        .commit_from_memory(&id.bytes())
        .map_err(|error| RuntimeError::Session {
            model: id,
            reason: error.to_string(),
        })
}

fn lock_provider(active: &Mutex<ResolvedProvider>) -> std::sync::MutexGuard<'_, ResolvedProvider> {
    active.lock().unwrap_or_else(|poisoned| {
        warn!("execution provider lock was poisoned; recovering state");
        poisoned.into_inner()
    })
}

fn recovery_providers(current: ResolvedProvider) -> impl Iterator<Item = ResolvedProvider> {
    let fallback = (current == ResolvedProvider::Coreml).then_some(ResolvedProvider::Cpu);
    std::iter::once(current).chain(fallback)
}

fn recover_model<T>(
    model: ModelId,
    current: ResolvedProvider,
    mut rebuild: impl FnMut(ResolvedProvider) -> Result<(), RuntimeError>,
    mut run: impl FnMut() -> Result<T, RuntimeError>,
) -> Result<T, RuntimeError> {
    let mut last_error = None;
    for provider in recovery_providers(current) {
        if let Err(error) = rebuild(provider) {
            warn!(
                model = %model,
                provider = provider.as_str(),
                error = %error,
                "session rebuild failed during recovery"
            );
            last_error = Some(error);
            continue;
        }
        match run() {
            Ok(value) => return Ok(value),
            Err(error) if error.is_healable() => {
                warn!(
                    model = %model,
                    provider = provider.as_str(),
                    error = %error,
                    "rebuilt session still failed inference"
                );
                last_error = Some(error);
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or_else(|| RuntimeError::Session {
        model,
        reason: "no recovery provider succeeded".to_string(),
    }))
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
    fn recovery_retries_coreml_then_falls_back_to_cpu_after_failed_inference() {
        use std::cell::{Cell, RefCell};

        let rebuilt = RefCell::new(Vec::new());
        let attempts = RefCell::new(Vec::new());
        let active = Cell::new(ResolvedProvider::Cpu);
        let result = recover_model(
            ModelId::FaceDetection,
            ResolvedProvider::Coreml,
            |provider| {
                rebuilt.borrow_mut().push(provider);
                active.set(provider);
                Ok(())
            },
            || {
                let provider = active.get();
                attempts.borrow_mut().push(provider);
                if provider == ResolvedProvider::Coreml {
                    Err(RuntimeError::Inference {
                        model: ModelId::FaceDetection,
                        reason: "transient failure".to_string(),
                    })
                } else {
                    Ok(9_u32)
                }
            },
        );
        assert_eq!(result.ok(), Some(9));
        assert_eq!(
            rebuilt.into_inner(),
            vec![ResolvedProvider::Coreml, ResolvedProvider::Cpu]
        );
        assert_eq!(
            attempts.into_inner(),
            vec![ResolvedProvider::Coreml, ResolvedProvider::Cpu]
        );
    }

    #[test]
    fn recovery_falls_back_when_coreml_rebuild_fails() {
        let mut rebuilt = Vec::new();
        let mut attempts = 0;
        let result = recover_model(
            ModelId::FaceDetection,
            ResolvedProvider::Coreml,
            |provider| {
                rebuilt.push(provider);
                if provider == ResolvedProvider::Coreml {
                    Err(fake_failure(ModelId::FaceDetection))
                } else {
                    Ok(())
                }
            },
            || {
                attempts += 1;
                Ok(5_u32)
            },
        );
        assert_eq!(result.ok(), Some(5));
        assert_eq!(attempts, 1);
        assert_eq!(
            rebuilt,
            vec![ResolvedProvider::Coreml, ResolvedProvider::Cpu]
        );
    }

    #[test]
    fn recovery_does_not_retry_cpu_failures() {
        let mut rebuilt = Vec::new();
        let mut attempts = 0;
        let result: Result<u32, RuntimeError> = recover_model(
            ModelId::FaceDetection,
            ResolvedProvider::Cpu,
            |provider| {
                rebuilt.push(provider);
                Ok(())
            },
            || {
                attempts += 1;
                Err(RuntimeError::Inference {
                    model: ModelId::FaceDetection,
                    reason: "persistent failure".to_string(),
                })
            },
        );
        assert!(matches!(result, Err(RuntimeError::Inference { .. })));
        assert_eq!(attempts, 1);
        assert_eq!(rebuilt, vec![ResolvedProvider::Cpu]);
    }

    #[test]
    fn recovery_stops_on_non_healable_error() {
        let mut rebuilt = Vec::new();
        let mut attempts = 0;
        let result: Result<u32, RuntimeError> = recover_model(
            ModelId::FaceDetection,
            ResolvedProvider::Coreml,
            |provider| {
                rebuilt.push(provider);
                Ok(())
            },
            || {
                attempts += 1;
                Err(RuntimeError::InputSize {
                    model: ModelId::FaceDetection,
                    expected: 49_152,
                    actual: 4,
                })
            },
        );
        assert!(matches!(result, Err(RuntimeError::InputSize { .. })));
        assert_eq!(attempts, 1);
        assert_eq!(rebuilt, vec![ResolvedProvider::Coreml]);
    }

    #[test]
    fn poisoned_session_lock_is_rebuilt_for_the_next_run() {
        let _serial = crate::MODEL_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = Runtime::new(ExecutionProvider::Cpu).expect("cpu runtime");
        let model = runtime.load(ModelId::FaceDetection).expect("face detector");
        assert_eq!(model.rebuild_count(), 0);
        let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = model.state.lock().expect("session lock");
            panic!("poison session lock for test");
        }));
        assert!(poisoned.is_err());
        assert!(model.state.is_poisoned());

        let input = vec![0.0_f32; model.input_len()];
        let outputs = model.run(&input).expect("rebuilt session runs");
        assert_eq!(outputs.len(), 2);
        assert_eq!(model.rebuild_count(), 1);
        assert!(!model.state.is_poisoned());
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
