//! Port of `api/services/openPathInFileManager.ts` — open a path with the OS
//! file manager / default handler (the HTTP/API fallback path).
//!
//! In Node, `openPath` prefers `electron.shell` only when NOT
//! `shouldUseOsOpenCommands()`. The Rust backend never runs inside the Electron
//! main process (there is no `process.versions.electron`), so
//! `shouldUseOsOpenCommands()` is always `true` and only this OS-command path is
//! reached — exactly like the Electron API child running with
//! `ELECTRON_RUN_AS_NODE=1`.

use crate::paths::win32_normalize;

/// Extensions the OS would run rather than display (`electron/localFileSafety.ts`).
const LAUNCHABLE_EXTENSIONS: &[&str] = &[
    // Windows
    "exe", "com", "bat", "cmd", "msi", "msp", "scr", "pif", "cpl", "hta", "jar", "js", "jse", "vbs", "vbe", "wsf",
    "wsh", "ps1", "psm1", "reg", "lnk", "url", "appref-ms", "application", "gadget", "inf", "settingcontent-ms",
    // macOS
    "app", "command", "tool", "pkg", "mpkg", "workflow", "terminal", "scpt", "applescript", "fileloc", "webloc",
    // Linux / Unix
    "sh", "bash", "zsh", "csh", "ksh", "run", "bin", "desktop", "appimage", "deb", "rpm", "py", "pl", "rb",
];

/// `isLaunchablePath`: programs, scripts and app bundles are revealed in their
/// folder instead of launched, so a crafted library entry cannot start a
/// program with one click.
pub fn is_launchable_path(target: &str) -> bool {
    let trimmed = target.trim_end_matches(['/', '\\']);
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    // path.extname: the last dot, not a leading one.
    match base.rfind('.') {
        Some(i) if i > 0 => {
            let ext = base[i + 1..].to_lowercase();
            LAUNCHABLE_EXTENSIONS.contains(&ext.as_str())
        }
        _ => false,
    }
}

/// `openPathInFileManager(rawPath, { revealInFolder })`. Returns `Err(message)`
/// on failure — the controller surfaces it via `fail(apiErrorMessage(err) ||
/// 'Failed to open path')`.
pub fn open_path_in_file_manager(raw_path: &str, reveal_in_folder: bool) -> Result<(), String> {
    // `const targetPath = path.normalize(String(rawPath || ''))`.
    let target_path = win32_normalize(raw_path);
    // `if (!targetPath) throw new Error('Path is required')`. `path.normalize('')`
    // is `'.'`, so this only triggers for a genuinely empty normalized result.
    if target_path.is_empty() {
        return Err("Path is required".to_string());
    }
    run_open(&target_path, reveal_in_folder)
}

/// The raw command line handed to `explorer.exe`. Explorer parses its own
/// command line: `arg()` would wrap a path with spaces as
/// `"/select,C:\a b\c.mp4"`, which Explorer does not understand and answers by
/// opening Documents. Only the path is quoted (`/select,"C:\a b\c.mp4"`);
/// Windows paths cannot contain `"`, so no escaping is needed.
#[cfg(any(windows, test))]
fn windows_explorer_command_line(target_path: &str, reveal_in_folder: bool) -> String {
    let trimmed = target_path.trim_end_matches(['/', '\\']);
    if reveal_in_folder {
        // A trailing slash breaks /select.
        format!("/select,\"{trimmed}\"")
    } else if trimmed.ends_with(':') {
        // `C:` alone means the drive's current directory; keep the root slash.
        format!("\"{trimmed}\\\"")
    } else {
        format!("\"{trimmed}\"")
    }
}

#[cfg(windows)]
fn run_open(target_path: &str, reveal_in_folder: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let arg = windows_explorer_command_line(target_path, reveal_in_folder);

    match Command::new("explorer.exe").raw_arg(&arg).status() {
        Ok(status) => {
            // `isBenignWindowsExplorerExit`: explorer.exe often exits with code 1
            // even on success, so treat 0 and 1 as success.
            if status.success() || status.code() == Some(1) {
                Ok(())
            } else {
                Err(format!("Command failed: explorer.exe {arg}"))
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(target_os = "macos")]
fn run_open(target_path: &str, reveal_in_folder: bool) -> Result<(), String> {
    use std::process::Command;
    // `open -R <path>` reveals; `open <path>` opens.
    let mut cmd = Command::new("open");
    if reveal_in_folder {
        cmd.arg("-R");
    }
    cmd.arg(target_path);
    match cmd.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err("Command failed: open".to_string()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn run_open(target_path: &str, reveal_in_folder: bool) -> Result<(), String> {
    use std::process::Command;
    // Linux / other: reveal ≈ open the parent folder.
    let open_target = if reveal_in_folder {
        match std::path::Path::new(target_path).parent() {
            Some(p) => p.to_string_lossy().into_owned(),
            None => target_path.to_string(),
        }
    } else {
        target_path.to_string()
    };
    match Command::new("xdg-open").arg(&open_target).status() {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err("Command failed: xdg-open".to_string()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{is_launchable_path, windows_explorer_command_line};

    #[test]
    fn explorer_select_quotes_only_the_path() {
        assert_eq!(
            windows_explorer_command_line(r"C:\Videos\Jane Doe\clip, part 1.mp4", true),
            r#"/select,"C:\Videos\Jane Doe\clip, part 1.mp4""#,
        );
        assert_eq!(windows_explorer_command_line(r"C:\Videos\Jane Doe\", false), r#""C:\Videos\Jane Doe""#);
        assert_eq!(windows_explorer_command_line(r"D:\", false), r#""D:\""#);
    }

    #[test]
    fn launchable_paths_are_detected() {
        assert!(is_launchable_path("C:/x/setup.EXE"));
        assert!(is_launchable_path("/Applications/Foo.app/"));
        assert!(is_launchable_path("/home/u/run.sh"));
        assert!(!is_launchable_path("C:/x/movie.mp4"));
        assert!(!is_launchable_path("/home/u/.bashrc"));
        assert!(!is_launchable_path("/home/u/folder"));
    }
}
