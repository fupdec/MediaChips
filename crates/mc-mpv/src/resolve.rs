//! Port of `resolveLibmpvPath` from `electron/mpvNative.ts`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
  Darwin,
  Win32,
  Other,
}

impl Platform {
  pub fn current() -> Self {
    if cfg!(target_os = "macos") {
      Platform::Darwin
    } else if cfg!(windows) {
      Platform::Win32
    } else {
      Platform::Other
    }
  }
}

/// Resolve the libmpv shared library path.
///
/// Candidate order matches Electron:
/// - `MPV_LIB` env override
/// - bundled `Resources/mpv/…` (or `resourcesPath/mpv/…`)
/// - Homebrew / `/usr/local` on macOS
/// - `native/mpv-view/lib/libmpv-2.dll` on Windows (cwd-relative, via `cwd`)
pub fn resolve_libmpv_path(
  resources_path: Option<&Path>,
  env: &HashMap<String, String>,
  platform: Platform,
  cwd: Option<&Path>,
  exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
  let mut candidates: Vec<PathBuf> = Vec::new();

  if let Some(override_path) = env.get("MPV_LIB").filter(|v| !v.is_empty()) {
    candidates.push(PathBuf::from(override_path));
  }

  match platform {
    Platform::Win32 => {
      if let Some(resources) = resources_path {
        candidates.push(resources.join("mpv").join("libmpv-2.dll"));
        candidates.push(resources.join("mpv").join("mpv-2.dll"));
      }
      if let Some(cwd) = cwd {
        candidates.push(cwd.join("native").join("mpv-view").join("lib").join("libmpv-2.dll"));
      }
    }
    Platform::Darwin => {
      if let Some(resources) = resources_path {
        candidates.push(resources.join("mpv").join("libmpv.2.dylib"));
      }
      candidates.push(PathBuf::from("/opt/homebrew/lib/libmpv.2.dylib"));
      candidates.push(PathBuf::from("/opt/homebrew/lib/libmpv.dylib"));
      candidates.push(PathBuf::from("/usr/local/lib/libmpv.2.dylib"));
      candidates.push(PathBuf::from("/usr/local/lib/libmpv.dylib"));
    }
    Platform::Other => {}
  }

  candidates.into_iter().find(|p| exists(p))
}

/// Convenience: resolve using process env, cwd, and `std::fs::exists`.
pub fn resolve_libmpv_path_default(resources_path: Option<&Path>) -> Option<PathBuf> {
  let env: HashMap<String, String> = std::env::vars().collect();
  let cwd = std::env::current_dir().ok();
  resolve_libmpv_path(
    resources_path,
    &env,
    Platform::current(),
    cwd.as_deref(),
    |p| p.exists(),
  )
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::collections::HashSet;

  fn touch(root: &Path, parts: &[&str]) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in parts {
      path.push(part);
    }
    if let Some(parent) = path.parent() {
      std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, b"").unwrap();
    path
  }

  #[test]
  fn prefers_mpv_lib_then_bundled_on_darwin() {
    let dir = tempfile_dir("mpv-resolve-darwin");
    let override_path = touch(&dir, &["custom", "libmpv.dylib"]);
    let bundled = touch(&dir, &["Resources", "mpv", "libmpv.2.dylib"]);
    let resources = dir.join("Resources");

    let mut env = HashMap::new();
    env.insert("MPV_LIB".into(), override_path.to_string_lossy().into_owned());
    let exists = |p: &Path| p.exists();
    assert_eq!(
      resolve_libmpv_path(Some(&resources), &env, Platform::Darwin, None, exists),
      Some(override_path)
    );

    let env = HashMap::new();
    assert_eq!(
      resolve_libmpv_path(Some(&resources), &env, Platform::Darwin, None, exists),
      Some(bundled)
    );
  }

  #[test]
  fn looks_for_libmpv_2_dll_on_windows() {
    let dir = tempfile_dir("mpv-resolve-win");
    let override_path = touch(&dir, &["custom", "libmpv-2.dll"]);
    let bundled = touch(&dir, &["Resources", "mpv", "libmpv-2.dll"]);
    let resources = dir.join("Resources");

    let mut env = HashMap::new();
    env.insert("MPV_LIB".into(), override_path.to_string_lossy().into_owned());
    let exists = |p: &Path| p.exists();
    assert_eq!(
      resolve_libmpv_path(Some(&resources), &env, Platform::Win32, None, exists),
      Some(override_path)
    );

    let env = HashMap::new();
    assert_eq!(
      resolve_libmpv_path(Some(&resources), &env, Platform::Win32, None, exists),
      Some(bundled)
    );
  }

  #[test]
  fn returns_none_when_nothing_exists() {
    let env = HashMap::new();
    let known: HashSet<PathBuf> = HashSet::new();
    let exists = |p: &Path| known.contains(p);
    assert_eq!(
      resolve_libmpv_path(None, &env, Platform::Darwin, None, exists),
      None
    );
  }

  fn tempfile_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
      "{prefix}-{}",
      std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
  }
}
