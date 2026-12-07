//! Exposes the root package.json version as `MC_APP_VERSION`, so the About
//! dialog shows the release version instead of a hard-coded one.

use std::path::Path;

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../package.json");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let text = std::fs::read_to_string(&manifest).expect("read package.json");
    let version = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("\"version\":"))
        .and_then(|v| v.trim().trim_end_matches(',').trim().strip_prefix('"')?.strip_suffix('"').map(str::to_string))
        .expect("package.json version");
    println!("cargo:rustc-env=MC_APP_VERSION={version}");
}
