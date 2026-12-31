mod common;

use common::{FakeBackend, descriptor};
use dixi_vision::{CameraBackend, CameraDescriptor, NokhwaBackend, list_cameras_with};

#[test]
fn device_less_backend_lists_empty_with_success() {
    let backend = FakeBackend::new(Vec::new());
    let listed = list_cameras_with(&backend).expect("empty list succeeds");
    assert!(listed.is_empty());
    assert_eq!(backend.list().expect("direct list succeeds"), Vec::new());
}

#[test]
fn listed_descriptors_keep_ids_names_and_order() {
    let backend = FakeBackend::new(vec![descriptor("0"), descriptor("usb-cam")]);
    let listed = list_cameras_with(&backend).expect("list succeeds");
    assert_eq!(
        listed,
        vec![
            CameraDescriptor {
                id: "0".into(),
                name: "Camera 0".into(),
            },
            CameraDescriptor {
                id: "usb-cam".into(),
                name: "Camera usb-cam".into(),
            },
        ]
    );
}

#[test]
fn nokhwa_backend_implements_shared_backend_trait() {
    fn assert_backend<T: CameraBackend + Send + Sync>() {}
    assert_backend::<NokhwaBackend>();
}
