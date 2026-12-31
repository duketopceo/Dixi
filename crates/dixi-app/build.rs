use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let output = Command::new("clang")
        .arg("--print-resource-dir")
        .output()
        .expect("clang is required to locate the macOS compiler runtime");
    if !output.status.success() {
        panic!(
            "clang --print-resource-dir failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let resource = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let darwin = resource.join("lib").join("darwin");
    println!("cargo:rustc-link-search=native={}", darwin.display());
    println!("cargo:rustc-link-arg=-lclang_rt.osx");
    println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_OS");
}
