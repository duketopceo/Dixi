//! Camera listing shared by the `dixi cameras` command.

use dixi_vision::{CameraBackend, CameraDescriptor, CameraError};

/// Renders a camera list as JSON or one `id<TAB>name` line per camera.
pub fn render_cameras(cameras: &[CameraDescriptor], json: bool) -> Result<String, CameraError> {
    if json {
        return serde_json::to_string(cameras).map_err(|err| CameraError::Backend {
            device: "cameras".into(),
            reason: format!("failed to encode camera list: {err}"),
        });
    }
    Ok(cameras
        .iter()
        .map(|camera| format!("{}\t{}", camera.id, camera.name))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Lists cameras through the backend and renders the result.
pub fn run_cameras(backend: &dyn CameraBackend, json: bool) -> Result<String, CameraError> {
    let cameras = backend.list()?;
    render_cameras(&cameras, json)
}
