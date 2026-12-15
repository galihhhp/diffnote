use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

const API_URL: &str = "https://api.github.com/repos/galihhhp/diffnote/releases/latest";

fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .or_else(|| std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".cache")))?;
    Some(base.join("diffnote").join("update-check"))
}

fn latest_version() -> Option<String> {
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "3", API_URL])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let body = String::from_utf8_lossy(&output.stdout);
    let after_key = body.get(body.find("\"tag_name\"")? + 10..)?;
    let value = after_key
        .get(after_key.find(':')? + 1..)?
        .trim_start()
        .strip_prefix('"')?;
    let end = value.find('"')?;
    Some(value[..end].trim_start_matches('v').to_string())
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.trim().split('.');
    Some((
        parts.next()?.parse::<u64>().ok()?,
        parts.next()?.parse::<u64>().ok()?,
        parts.next()?.parse::<u64>().ok()?,
    ))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(new), Some(old)) => new > old,
        _ => false,
    }
}

fn remember(version: &str) {
    let Some(path) = cache_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, version);
}

fn cache_is_fresh() -> bool {
    let Some(path) = cache_path() else { return false };
    let Ok(modified) = std::fs::metadata(&path).and_then(|file| file.modified()) else {
        return false;
    };
    modified
        .elapsed()
        .is_ok_and(|age| age.as_secs() < 24 * 60 * 60)
}

pub fn spawn_check() {
    if cache_is_fresh() {
        return;
    }
    std::thread::spawn(|| {
        let Some(version) = latest_version() else { return };
        remember(&version);
    });
}

pub fn nudge() {
    let Some(path) = cache_path() else { return };
    let Ok(version) = std::fs::read_to_string(&path) else { return };
    let version = version.trim();
    if is_newer(version, env!("CARGO_PKG_VERSION")) {
        eprintln!(
            "diffnote {} available (you have {}) → run `diffnote upgrade`",
            version,
            env!("CARGO_PKG_VERSION")
        );
    }
}

fn asset_name() -> Result<String> {
    let arch = std::env::consts::ARCH;
    let os = std::env::consts::OS;
    let target = match (os, arch) {
        ("macos", "aarch64") => "aarch64-apple-darwin.tar.xz",
        ("macos", "x86_64") => "x86_64-apple-darwin.tar.xz",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu.tar.xz",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu.tar.xz",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc.zip",
        _ => bail!("no prebuilt binary for {os}/{arch}, build from source with ./build.sh"),
    };
    Ok(format!("diffnote-{target}"))
}

fn find_binary(dir: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) { "diffnote.exe" } else { "diffnote" };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else { continue };
        for entry in entries.flatten() {
            let child = entry.path();
            if child.is_dir() {
                stack.push(child);
            } else if child.file_name().is_some_and(|file| file == name) {
                return Some(child);
            }
        }
    }
    None
}

fn replace_exe(source: &Path) -> Result<PathBuf> {
    let current = std::env::current_exe()?.canonicalize()?;
    let old = current.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&current, &old)?;
    if let Err(error) = std::fs::copy(source, &current) {
        let _ = std::fs::rename(&old, &current);
        return Err(error.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&current, std::fs::Permissions::from_mode(0o755))?;
        let _ = std::fs::remove_file(&old);
    }
    Ok(current)
}

fn local_sha256(path: &Path) -> Option<String> {
    let output = Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .or_else(|| {
            Command::new("sha256sum")
                .arg(path)
                .output()
                .ok()
                .filter(|output| output.status.success())
        })?;
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .map(str::to_string)
}

fn verify_checksum(archive: &Path, url: &str) -> Result<()> {
    let response = Command::new("curl")
        .args(["-fsSL", "--max-time", "30"])
        .arg(format!("{url}.sha256"))
        .output()?;
    if !response.status.success() {
        bail!("checksum unavailable: {url}.sha256");
    }
    let expected = String::from_utf8_lossy(&response.stdout)
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let actual = local_sha256(archive)
        .ok_or_else(|| anyhow::anyhow!("no shasum or sha256sum available"))?;
    if expected != actual {
        bail!("checksum mismatch for {}", archive.display());
    }
    Ok(())
}

pub fn run(rest: &[String]) -> Result<()> {
    let check_only = rest.iter().any(|arg| arg == "--check");
    let Some(latest) = latest_version() else {
        bail!("could not reach github releases: install curl or check your network");
    };
    let current = env!("CARGO_PKG_VERSION");
    if !is_newer(&latest, current) {
        remember(&latest);
        println!("diffnote {current} is up to date");
        return Ok(());
    }
    if check_only {
        println!("diffnote {latest} available (you have {current})");
        return Ok(());
    }
    println!("updating {current} -> {latest}");
    let asset = asset_name()?;
    let url = format!(
        "https://github.com/galihhhp/diffnote/releases/download/v{latest}/{asset}"
    );
    let dir = std::env::temp_dir().join(format!("diffnote-upgrade-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let archive = dir.join(&asset);
    let status = Command::new("curl")
        .args(["-fsSL", "--max-time", "120", "-o"])
        .arg(&archive)
        .arg(&url)
        .status()?;
    if !status.success() {
        bail!("download failed: {url}");
    }
    verify_checksum(&archive, &url)?;
    let status = Command::new("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&dir)
        .status()?;
    if !status.success() {
        bail!("extract failed: {}", archive.display());
    }
    let binary = find_binary(&dir).ok_or_else(|| anyhow::anyhow!("no diffnote binary in archive"))?;
    let installed = replace_exe(&binary)?;
    let _ = std::fs::remove_dir_all(&dir);
    remember(&latest);
    println!("updated to {latest} at {}", installed.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number_not_text() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("0.2.5", "0.2.4"));
        assert!(!is_newer("0.2.4", "0.2.4"));
        assert!(!is_newer("0.2.4", "0.10.0"));
        assert!(!is_newer("garbage", "0.2.4"));
    }

    #[test]
    fn current_platform_has_a_prebuilt_asset() {
        assert!(asset_name().unwrap().starts_with("diffnote-"));
    }
}
