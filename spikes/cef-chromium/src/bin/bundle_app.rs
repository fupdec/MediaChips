//! Thin wrapper around `cef::build_util` so we can assemble the macOS .app
//! without cloning the whole cef-rs workspace.
#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use cef::build_util::mac::{BundleInfo, build_bundle};
    use semver::Version;
    use std::{env, path::PathBuf};

    let out = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/bundle"));
    let info = BundleInfo {
        name: "cefsimple".into(),
        identifier: "app.mediachips.spike.cefsimple".into(),
        display_name: "CEF Chromium Spike".into(),
        development_region: "English".into(),
        version: Version::parse("0.1.0")?,
    };
    let path = build_bundle(&out, "cefsimple", info)?;
    println!("Run the app from {}", path.display());
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("bundle_app is macOS-only for this spike");
    std::process::exit(1);
}
