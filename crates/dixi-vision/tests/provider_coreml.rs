use dixi_core::settings::ExecutionProvider;
use dixi_vision::runtime::{ResolvedProvider, Runtime};

#[cfg(target_os = "macos")]
#[test]
fn auto_provider_prefers_coreml_or_falls_back_to_cpu() {
    use dixi_vision::models::ModelId;

    let runtime = match Runtime::new(ExecutionProvider::Auto) {
        Ok(runtime) => runtime,
        Err(error) => panic!("auto runtime must initialize: {error}"),
    };
    let model = match runtime.load(ModelId::FaceDetection) {
        Ok(model) => model,
        Err(error) => panic!("face detector must load on either provider: {error}"),
    };
    assert_eq!(model.provider(), runtime.provider());
    assert!(matches!(
        model.provider(),
        ResolvedProvider::Coreml | ResolvedProvider::Cpu
    ));
    let outputs = match model.run(&vec![0.0_f32; model.input_len()]) {
        Ok(outputs) => outputs,
        Err(error) => panic!("inference must succeed on resolved provider: {error}"),
    };
    assert_eq!(outputs.len(), 2);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn coreml_request_without_platform_support_falls_back_to_cpu() {
    let runtime = match Runtime::new(ExecutionProvider::Coreml) {
        Ok(runtime) => runtime,
        Err(error) => panic!("runtime must initialize with cpu fallback: {error}"),
    };
    assert_eq!(runtime.provider(), ResolvedProvider::Cpu);
    assert_eq!(runtime.requested_provider(), ExecutionProvider::Coreml);
}
