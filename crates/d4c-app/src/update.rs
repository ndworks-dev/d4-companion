//! Updating D4 Companion from its GitHub releases.
//!
//! The app looks up the latest release at start and every few hours, and
//! installs one only when the user asks. Installing downloads the release
//! package, checks it against the release's `SHA256SUMS.txt` and swaps the
//! executable: Windows won't overwrite a running exe but lets it be renamed,
//! so the old one moves aside as `d4-companion.old.exe` and the new one takes
//! its name. The app then restarts into it, and the next start deletes the
//! old file. Windows' own `tar.exe` unpacks the zip.
//!
//! Everything here blocks; callers run it off the UI thread.

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use d4c_core::{i18n::t, tr};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// CI builds take the repository they were built from, so a fork updates
/// from its own releases.
const REPO: &str = match option_env!("GITHUB_REPOSITORY") {
    Some(repo) => repo,
    None => "ndworks-dev/d4-companion",
};
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const EXE_NAME: &str = "d4-companion.exe";
const PACKAGE_PREFIX: &str = "D4-Companion-";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    /// The release page, for its notes.
    pub page: String,
    zip_name: String,
    zip_url: String,
    sums_url: String,
}

/// `0.3.1` or `v0.3.1` as comparable numbers; anything after `-` or `+` is
/// ignored.
fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

pub fn is_newer(version: &str) -> bool {
    matches!(
        (parse_version(version), parse_version(CURRENT)),
        (Some(l), Some(c)) if l > c
    )
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(format!("d4-companion/{CURRENT}"))
        .timeout(Duration::from_secs(600))
        .https_only(true)
        .build()
        .map_err(|e| e.to_string())
}

fn get(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>, String> {
    let resp = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    resp.bytes().map(|b| b.to_vec()).map_err(|e| e.to_string())
}

pub fn latest_release() -> Result<Release, String> {
    let client = client()?;
    let body = get(
        &client,
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
    )?;
    let v: Value = serde_json::from_slice(&body).map_err(|e| {
        tr!(
            "Unexpected response from GitHub: {e}",
            "Resposta inesperada do GitHub: {e}"
        )
    })?;
    let tag = v["tag_name"].as_str().ok_or(t(
        "The latest release has no tag",
        "A última versão não tem tag",
    ))?;
    let version = tag.trim_start_matches('v').to_string();
    if parse_version(&version).is_none() {
        return Err(tr!(
            "The latest release has an unexpected tag: {tag}",
            "A última versão tem uma tag inesperada: {tag}"
        ));
    }
    let assets = v["assets"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let asset = |pick: &dyn Fn(&str) -> bool| {
        assets.iter().find_map(|a| {
            let name = a["name"].as_str().filter(|n| pick(n))?;
            Some((
                name.to_string(),
                a["browser_download_url"].as_str()?.to_string(),
            ))
        })
    };
    let (zip_name, zip_url) =
        asset(&|n| n.starts_with(PACKAGE_PREFIX) && n.ends_with("-windows-x64.zip")).ok_or_else(
            || {
                tr!(
                    "{tag} has no Windows package",
                    "{tag} não tem pacote para Windows"
                )
            },
        )?;
    let (_, sums_url) = asset(&|n| n == "SHA256SUMS.txt")
        .ok_or_else(|| tr!("{tag} has no checksums", "{tag} não tem checksums"))?;
    let page = v["html_url"].as_str().unwrap_or_default().to_string();
    Ok(Release {
        version,
        page,
        zip_name,
        zip_url,
        sums_url,
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The hash `SHA256SUMS.txt` lists for `name`.
fn expected_sum(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

fn update_dir() -> PathBuf {
    d4c_data::default_cache_dir()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir)
        .join("update")
}

fn old_exe(exe: &Path) -> PathBuf {
    exe.with_extension("old.exe")
}

fn system32(exe: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join("System32").join(exe)
}

/// Download, check and put `release` in place of the running executable.
/// Returns the path to start the new version from.
pub fn install(release: &Release) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = update_dir();
    let _ = fs::remove_dir_all(&dir);
    let files = dir.join("files");
    fs::create_dir_all(&files).map_err(|e| format!("{}: {e}", files.display()))?;

    let client = client()?;
    let package = get(&client, &release.zip_url)?;
    let sums = String::from_utf8_lossy(&get(&client, &release.sums_url)?).into_owned();
    let expected = expected_sum(&sums, &release.zip_name).ok_or(t(
        "The checksums do not list the package",
        "Os checksums não listam o pacote",
    ))?;
    if hex(&Sha256::digest(&package)) != expected {
        return Err(t(
            "The downloaded package does not match the checksum",
            "O pacote baixado não confere com o checksum",
        )
        .into());
    }
    let zip = dir.join(&release.zip_name);
    fs::write(&zip, &package).map_err(|e| format!("{}: {e}", zip.display()))?;

    let out = Command::new(system32("tar.exe"))
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&files)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("tar.exe: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "tar.exe: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let new = files.join(EXE_NAME);
    if !new.exists() {
        return Err(tr!(
            "The package has no {EXE_NAME}",
            "O pacote não tem {EXE_NAME}"
        ));
    }

    let old = old_exe(&exe);
    let _ = fs::remove_file(&old);
    let replace_err = |e: std::io::Error| {
        tr!(
            "Could not replace {}: {e}",
            "Não foi possível substituir {}: {e}",
            exe.display()
        )
    };
    fs::rename(&exe, &old).map_err(replace_err)?;
    if let Err(e) = fs::copy(&new, &exe) {
        let _ = fs::rename(&old, &exe);
        return Err(replace_err(e));
    }
    // The licenses travel with the binary; refresh them too.
    if let Some(install_dir) = exe.parent()
        && let Ok(entries) = fs::read_dir(&files)
    {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name != EXE_NAME {
                let _ = fs::copy(entry.path(), install_dir.join(name));
            }
        }
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(exe)
}

/// Delete what the last update left behind. The previous process may still
/// be exiting and holding its exe, so keep trying for a little while.
pub fn clean_up() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = old_exe(&exe);
    let _ = fs::remove_dir_all(update_dir());
    if !old.exists() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..30 {
            if fs::remove_file(&old).is_ok() || !old.exists() {
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

static RESTART: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Start `exe` once this process has shut down.
pub fn restart_into(exe: PathBuf) {
    *RESTART.lock().unwrap_or_else(|e| e.into_inner()) = Some(exe);
}

/// Called last thing in `main`, after the window and the global hotkeys are
/// gone, so the new process can register them.
pub fn restart_if_requested() {
    if let Some(exe) = RESTART.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = Command::new(exe).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.3.1"), Some((0, 3, 1)));
        assert_eq!(parse_version("1.10.0-rc.1"), Some((1, 10, 0)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
    }

    #[test]
    fn checksums() {
        assert_eq!(
            hex(&Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let sums = "AA11  install.ps1\r\nbb22  D4-Companion-0.3.1-windows-x64.zip\r\n";
        assert_eq!(
            expected_sum(sums, "D4-Companion-0.3.1-windows-x64.zip").as_deref(),
            Some("bb22")
        );
        assert_eq!(
            expected_sum(sums, "D4-Companion-0.3.0-windows-x64.zip"),
            None
        );
    }

    #[test]
    fn old_name() {
        assert_eq!(
            old_exe(Path::new(r"C:\x\d4-companion.exe")),
            PathBuf::from(r"C:\x\d4-companion.old.exe")
        );
    }
}
