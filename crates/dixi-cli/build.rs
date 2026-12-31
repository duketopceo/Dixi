use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    // CoreML objects in ONNX Runtime call clang's availability helper.
    // Release LTO drops std's copy, so link Xcode's compiler runtime explicitly.
    let output = Command::new("clang")
        .arg("--print-file-name=libclang_rt.osx.a")
        .output()
        .expect("failed to run clang to locate libclang_rt.osx.a");
    if !output.status.success() {
        panic!(
            "clang failed to locate libclang_rt.osx.a: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let Some(directory) = path.parent().filter(|directory| directory.is_absolute()) else {
        panic!(
            "clang did not report an absolute libclang_rt.osx.a path: {}",
            path.display()
        );
    };
    println!("cargo:rustc-link-search=native={}", directory.display());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}
