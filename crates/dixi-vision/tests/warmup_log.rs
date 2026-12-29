use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use dixi_core::settings::ExecutionProvider;
use dixi_vision::models::ModelId;
use dixi_vision::runtime::Runtime;

#[derive(Clone, Default)]
struct CaptureWriter(Arc<Mutex<Vec<u8>>>);

struct CaptureGuard(Arc<Mutex<Vec<u8>>>);

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CaptureWriter {
    type Writer = CaptureGuard;

    fn make_writer(&'a self) -> Self::Writer {
        CaptureGuard(Arc::clone(&self.0))
    }
}

impl Write for CaptureGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self.0.lock() {
            Ok(mut buffer) => buffer.extend_from_slice(buf),
            Err(_) => return Err(io::Error::other("capture buffer poisoned")),
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn zero_tensor_warmup_completes_and_logs_elapsed_time() {
    let capture = CaptureWriter::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(capture.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let runtime = match Runtime::new(ExecutionProvider::Cpu) {
        Ok(runtime) => runtime,
        Err(error) => panic!("cpu runtime must initialize: {error}"),
    };
    let model = match runtime.load(ModelId::FaceDetection) {
        Ok(model) => model,
        Err(error) => panic!("face detector must load: {error}"),
    };
    let report = model
        .warmup_report()
        .unwrap_or_else(|| panic!("warmup report must exist"));
    let bytes = match capture.0.lock() {
        Ok(buffer) => buffer.clone(),
        Err(_) => panic!("capture buffer poisoned"),
    };
    let logs = String::from_utf8_lossy(&bytes);
    assert!(
        logs.contains("model warmup completed"),
        "missing warmup log: {logs}"
    );
    assert!(
        logs.contains("model=face_detection"),
        "missing model: {logs}"
    );
    assert!(
        logs.contains("provider=\"cpu\"") || logs.contains("provider=cpu"),
        "missing provider: {logs}"
    );
    let elapsed_field = logs
        .split("elapsed_us=")
        .nth(1)
        .unwrap_or_else(|| panic!("missing elapsed_us field: {logs}"));
    let digits: String = elapsed_field
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    assert!(!digits.is_empty(), "missing elapsed value: {logs}");
    let logged: u64 = match digits.parse() {
        Ok(value) => value,
        Err(error) => panic!("elapsed_us must parse: {error}"),
    };
    assert_eq!(logged, report.elapsed_us);
}
