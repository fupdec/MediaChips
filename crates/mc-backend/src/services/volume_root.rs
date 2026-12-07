//! Mount point a file path lives on, when it is one that can disappear as a whole:
//! an external or network drive. Checking it first lets a grid mark every file on an
//! unplugged drive / offline NAS share as missing with one filesystem call instead of
//! one per card, and keeps a hung share from tying up a thread per file.
//!
//! Port of `shared/volumeRoot.ts`. Returns `None` for paths on the system disk
//! (nothing to gain) and for anything that is not a plain absolute filesystem path
//! (URLs, virtual ZIP entries, remote sources).

/// `getVolumeRoot(filePath)`.
pub fn get_volume_root(file_path: &str) -> Option<String> {
    if file_path.is_empty() {
        return None;
    }

    // Windows UNC share: \\server\share\... (also accepts forward slashes)
    if let Some(root) = unc_share_root(file_path) {
        return Some(root);
    }

    // Windows drive letter other than the system drive C:.
    if let Some(root) = windows_drive_root(file_path) {
        return root;
    }

    // macOS external volumes.
    if let Some(root) = path_prefix_root(file_path, "/Volumes/") {
        return Some(root);
    }

    // Linux removable media and manual mounts.
    if let Some(root) = linux_user_media_root(file_path) {
        return Some(root);
    }
    if let Some(root) = path_prefix_root(file_path, "/mnt/") {
        return Some(root);
    }

    None
}

fn unc_share_root(file_path: &str) -> Option<String> {
    if file_path.starts_with("//?/") || file_path.starts_with(r"\\?\") {
        return None;
    }
    let bytes = file_path.as_bytes();
    if bytes.len() < 5 {
        return None;
    }
    let sep0 = bytes[0];
    let sep1 = bytes[1];
    if !is_slash(sep0) || !is_slash(sep1) {
        return None;
    }
    // /^([\\/]{2}[^\\/]+[\\/][^\\/]+)(?:[\\/]|$)/
    let rest = &file_path[2..];
    let server_end = rest.find(['/', '\\'])?;
    if server_end == 0 {
        return None;
    }
    let after_server = &rest[server_end + 1..];
    if after_server.is_empty() {
        return None;
    }
    let share_len = after_server
        .find(['/', '\\'])
        .unwrap_or(after_server.len());
    if share_len == 0 {
        return None;
    }
    // Preserve the caller's slash style in the captured root.
    Some(file_path[..2 + server_end + 1 + share_len].to_string())
}

fn windows_drive_root(file_path: &str) -> Option<Option<String>> {
    let bytes = file_path.as_bytes();
    if bytes.len() < 3 {
        return None;
    }
    if !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || !is_slash(bytes[2]) {
        return None;
    }
    let letter = (bytes[0] as char).to_ascii_uppercase();
    if letter == 'C' {
        return Some(None);
    }
    Some(Some(format!("{letter}:\\")))
}

/// `/Volumes/Name` or `/Volumes/Name/...` → `/Volumes/Name`.
fn path_prefix_root(file_path: &str, prefix: &str) -> Option<String> {
    if !file_path.starts_with(prefix) {
        return None;
    }
    let rest = &file_path[prefix.len()..];
    if rest.is_empty() {
        return None;
    }
    let name_len = rest.find('/').unwrap_or(rest.len());
    if name_len == 0 {
        return None;
    }
    Some(file_path[..prefix.len() + name_len].to_string())
}

/// `/media/user/disk` or `/run/media/user/disk`.
fn linux_user_media_root(file_path: &str) -> Option<String> {
    // /^\/(?:run\/)?media\/[^/]+\/[^/]+(?=\/|$)/
    let rest = if let Some(r) = file_path.strip_prefix("/run/media/") {
        ("/run/media/", r)
    } else if let Some(r) = file_path.strip_prefix("/media/") {
        ("/media/", r)
    } else {
        return None;
    };
    let (prefix, after) = rest;
    let user_end = after.find('/')?;
    if user_end == 0 {
        return None;
    }
    let after_user = &after[user_end + 1..];
    if after_user.is_empty() {
        return None;
    }
    let disk_len = after_user.find('/').unwrap_or(after_user.len());
    if disk_len == 0 {
        return None;
    }
    Some(format!(
        "{prefix}{}/{}",
        &after[..user_end],
        &after_user[..disk_len]
    ))
}

fn is_slash(b: u8) -> bool {
    b == b'/' || b == b'\\'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_mounts() {
        let cases = [
            ("/Volumes/Photos/2024/a.jpg", "/Volumes/Photos"),
            ("/Volumes/My Disk", "/Volumes/My Disk"),
            ("/media/anna/USB/a.jpg", "/media/anna/USB"),
            ("/run/media/anna/USB/a.jpg", "/run/media/anna/USB"),
            ("/mnt/nas/movies/a.mkv", "/mnt/nas"),
            (r"D:\Movies\a.mkv", r"D:\"),
            ("e:/Movies/a.mkv", r"E:\"),
            (r"\\nas\share\a.jpg", r"\\nas\share"),
            ("//nas/share/a.jpg", "//nas/share"),
        ];
        for (input, root) in cases {
            assert_eq!(get_volume_root(input).as_deref(), Some(root), "{input}");
        }
    }

    #[test]
    fn ignores_system_and_non_fs() {
        for input in [
            "/Users/anna/Pictures/a.jpg",
            r"C:\Users\anna\a.jpg",
            "/home/anna/a.jpg",
            "relative/a.jpg",
            "https://example.com/a.jpg",
            r"\\?\C:\long\path.jpg",
            "",
        ] {
            assert_eq!(get_volume_root(input), None, "{input}");
        }
    }
}
