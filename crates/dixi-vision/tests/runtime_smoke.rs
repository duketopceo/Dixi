use std::sync::Arc;

use dixi_core::settings::ExecutionProvider;
use dixi_vision::models::ModelId;
use dixi_vision::runtime::{
    ProviderParseError, ResolvedProvider, Runtime, RuntimeError, parse_provider,
};

fn expected_io(id: ModelId) -> (&'static str, &'static [&'static str]) {
    match id {
        ModelId::PalmDetection => ("input_1", &["Identity", "Identity_1"]),
        ModelId::HandLandmarks => (
            "input_1",
            &["Identity", "Identity_1", "Identity_2", "Identity_3"],
        ),
        ModelId::FaceDetection => ("input", &["regressors", "classificators"]),
        ModelId::FaceLandmarks => ("input_12", &["Identity", "Identity_1", "Identity_2"]),
        ModelId::FaceBlendshapes => (
            "serving_default_input_points:0",
            &["StatefulPartitionedCall:0"],
        ),
    }
}

fn cpu_runtime() -> Runtime {
    match Runtime::new(ExecutionProvider::Cpu) {
        Ok(runtime) => runtime,
        Err(error) => panic!("cpu runtime must initialize: {error}"),
    }
}

#[test]
fn cpu_runtime_loads_all_models_with_expected_inputs_and_outputs() {
    let runtime = cpu_runtime();
    assert_eq!(runtime.provider(), ResolvedProvider::Cpu);
    assert_eq!(runtime.requested_provider(), ExecutionProvider::Cpu);
    assert_eq!(runtime.manifest().models.len(), 5);
    for id in ModelId::ALL {
        let model = match runtime.load(id) {
            Ok(model) => model,
            Err(error) => panic!("loading {id} must succeed: {error}"),
        };
        let (input, outputs) = expected_io(id);
        assert_eq!(model.model(), id);
        assert_eq!(model.provider(), ResolvedProvider::Cpu);
        assert_eq!(model.inputs(), &[input.to_string()], "input name for {id}");
        assert_eq!(
            model.outputs(),
            outputs
                .iter()
                .map(|name| (*name).to_string())
                .collect::<Vec<_>>(),
            "output names for {id}"
        );
        let entry = runtime
            .manifest()
            .entry(id)
            .unwrap_or_else(|| panic!("manifest entry for {id}"));
        assert_eq!(model.input_shape(), entry.input_shape.as_slice());
        assert_eq!(
            model.input_len(),
            entry.input_shape.iter().product::<usize>()
        );
        assert_eq!(
            model.warmup_report().map(|report| report.model),
            Some(id),
            "load must warm up {id}"
        );
    }
}

#[test]
fn load_is_lazy_cached_and_warmup_all_reports_every_model() {
    let runtime = cpu_runtime();
    let first = match runtime.load(ModelId::PalmDetection) {
        Ok(model) => model,
        Err(error) => panic!("first load must succeed: {error}"),
    };
    let second = match runtime.load(ModelId::PalmDetection) {
        Ok(model) => model,
        Err(error) => panic!("second load must succeed: {error}"),
    };
    assert!(Arc::ptr_eq(&first, &second));
    let report = first
        .warmup_report()
        .unwrap_or_else(|| panic!("warmup report must exist"));
    assert_eq!(report.model, ModelId::PalmDetection);
    assert_eq!(report.provider, ResolvedProvider::Cpu);

    let fresh = cpu_runtime();
    let reports = match fresh.warmup_all() {
        Ok(reports) => reports,
        Err(error) => panic!("warmup_all must succeed: {error}"),
    };
    let models: Vec<ModelId> = reports.iter().map(|report| report.model).collect();
    assert_eq!(models, ModelId::ALL);
    assert!(
        reports
            .iter()
            .all(|report| report.provider == ResolvedProvider::Cpu)
    );
}

#[test]
fn provider_preference_records_cpu_and_rejects_unknown_names() {
    let runtime = cpu_runtime();
    assert_eq!(runtime.provider(), ResolvedProvider::Cpu);
    assert_eq!(parse_provider("cpu"), Ok(ExecutionProvider::Cpu));
    assert_eq!(parse_provider(" auto "), Ok(ExecutionProvider::Auto));
    assert_eq!(parse_provider("CoreML"), Ok(ExecutionProvider::Coreml));
    match parse_provider("bogus") {
        Err(error) => {
            let expected = ProviderParseError {
                value: "bogus".to_string(),
            };
            assert_eq!(error, expected);
            let message = error.to_string();
            assert!(message.contains("bogus"), "message was {message}");
            assert!(
                message.contains("auto, cpu, coreml"),
                "message was {message}"
            );
        }
        Ok(provider) => panic!("bogus provider must fail, got {provider:?}"),
    }
}

#[test]
fn inference_returns_typed_f32_outputs() {
    let runtime = cpu_runtime();
    let model = match runtime.load(ModelId::FaceDetection) {
        Ok(model) => model,
        Err(error) => panic!("face detector must load: {error}"),
    };
    let input = vec![0.0_f32; model.input_len()];
    let outputs = match model.run(&input) {
        Ok(outputs) => outputs,
        Err(error) => panic!("inference must succeed: {error}"),
    };
    assert_eq!(outputs.len(), 2);
    let regressors = outputs
        .get("regressors")
        .unwrap_or_else(|| panic!("missing regressors output"));
    assert_eq!(regressors.shape, vec![1, 896, 16]);
    assert_eq!(regressors.data.len(), 896 * 16);
    let classificators = outputs
        .get("classificators")
        .unwrap_or_else(|| panic!("missing classificators output"));
    assert_eq!(classificators.shape, vec![1, 896, 1]);
    assert_eq!(classificators.data.len(), 896);
    assert!(
        classificators.data.iter().all(|value| value.is_finite()),
        "outputs must be finite"
    );
}

#[test]
fn wrong_input_length_is_rejected() {
    let runtime = cpu_runtime();
    let model = match runtime.load(ModelId::FaceDetection) {
        Ok(model) => model,
        Err(error) => panic!("face detector must load: {error}"),
    };
    let result = model.run(&[0.0_f32; 4]);
    match result {
        Err(error @ RuntimeError::InputSize { .. }) => {
            assert!(matches!(
                &error,
                RuntimeError::InputSize {
                    expected: 49_152,
                    actual: 4,
                    ..
                }
            ));
            let message = error.to_string();
            assert!(message.contains("face_detection"), "message was {message}");
            assert!(message.contains("49152"), "message was {message}");
        }
        other => panic!("expected input size error, got {other:?}"),
    }
}
