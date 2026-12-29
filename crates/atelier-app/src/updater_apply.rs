use atelier_net::updater::{UpdateTarget, MAX_ASSET_BYTES};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallMode {
    MacosAppBundle { app_bundle: PathBuf },
    WindowsNsisInstaller { exe_path: PathBuf },
    WindowsPortableZip { exe_path: PathBuf },
    LinuxAppImage { appimage_path: PathBuf },
    LinuxPortableTarGz { exe_path: PathBuf },
    ManualFallback { target: UpdateTarget, reason: String },
}

impl InstallMode {
    pub fn target(&self) -> UpdateTarget {
        match self {
            Self::MacosAppBundle { .. } => UpdateTarget::MacosAarch64,
            Self::WindowsNsisInstaller { .. } => UpdateTarget::WindowsX8664Installer,
            Self::WindowsPortableZip { .. } => UpdateTarget::WindowsX8664Portable,
            Self::LinuxAppImage { .. } => UpdateTarget::LinuxX8664AppImage,
            Self::LinuxPortableTarGz { .. } => UpdateTarget::LinuxX8664Portable,
            Self::ManualFallback { target, .. } => *target,
        }
    }

    pub fn supports_auto_apply(&self) -> bool {
        !matches!(self, Self::ManualFallback { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyOutcome {
    RestartTriggered,
    ManualFallback { asset_path: PathBuf, reason: String },
}

pub fn is_dev_build_path(exe_path: &Path) -> bool {
    let normalized = exe_path.to_string_lossy().replace('\\', "/");
    normalized.contains("/target/debug/") || normalized.contains("/target/release/")
}

pub fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".rpg-atelier-write-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn find_macos_app_bundle(exe_path: &Path) -> Option<PathBuf> {
    let macos_dir = exe_path.parent()?;
    if macos_dir.file_name().and_then(|n| n.to_str()) != Some("MacOS") {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name().and_then(|n| n.to_str()) != Some("Contents") {
        return None;
    }
    let app_bundle = contents_dir.parent()?;
    app_bundle
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| e.eq_ignore_ascii_case("app"))?;
    Some(app_bundle.to_path_buf())
}

pub fn detect_install_mode_from(
    os: &str,
    exe_path: &Path,
    appimage_env: Option<&Path>,
    has_windows_uninstaller: bool,
    target_dir_writable: bool,
) -> InstallMode {
    match os {
        "macos" => {
            if is_dev_build_path(exe_path) {
                return InstallMode::ManualFallback {
                    target: UpdateTarget::MacosAarch64,
                    reason: String::from("Development build cannot self-update in place."),
                };
            }
            let Some(app_bundle) = find_macos_app_bundle(exe_path) else {
                return InstallMode::ManualFallback {
                    target: UpdateTarget::MacosAarch64,
                    reason: String::from("Running outside an .app bundle."),
                };
            };
            if !target_dir_writable {
                return InstallMode::ManualFallback {
                    target: UpdateTarget::MacosAarch64,
                    reason: String::from("Application folder is not writable."),
                };
            }
            InstallMode::MacosAppBundle { app_bundle }
        }
        "windows" => {
            let fallback_target = if has_windows_uninstaller {
                UpdateTarget::WindowsX8664Installer
            } else {
                UpdateTarget::WindowsX8664Portable
            };
            if is_dev_build_path(exe_path) {
                return InstallMode::ManualFallback {
                    target: fallback_target,
                    reason: String::from("Development build cannot self-update in place."),
                };
            }
            if has_windows_uninstaller {
                if !target_dir_writable {
                    return InstallMode::ManualFallback {
                        target: UpdateTarget::WindowsX8664Installer,
                        reason: String::from("Install folder is not writable; run the downloaded installer manually."),
                    };
                }
                return InstallMode::WindowsNsisInstaller {
                    exe_path: exe_path.to_path_buf(),
                };
            }
            if !target_dir_writable {
                return InstallMode::ManualFallback {
                    target: UpdateTarget::WindowsX8664Portable,
                    reason: String::from("Portable folder is not writable."),
                };
            }
            InstallMode::WindowsPortableZip {
                exe_path: exe_path.to_path_buf(),
            }
        }
        _ => {
            if let Some(appimage_path) = appimage_env.filter(|p| !p.as_os_str().is_empty()) {
                if is_dev_build_path(exe_path) {
                    return InstallMode::ManualFallback {
                        target: UpdateTarget::LinuxX8664AppImage,
                        reason: String::from("Development build cannot self-update in place."),
                    };
                }
                if !target_dir_writable {
                    return InstallMode::ManualFallback {
                        target: UpdateTarget::LinuxX8664AppImage,
                        reason: String::from("AppImage directory is not writable."),
                    };
                }
                return InstallMode::LinuxAppImage {
                    appimage_path: appimage_path.to_path_buf(),
                };
            }
            if is_dev_build_path(exe_path) {
                return InstallMode::ManualFallback {
                    target: UpdateTarget::LinuxX8664Portable,
                    reason: String::from("Development build cannot self-update in place."),
                };
            }
            if !target_dir_writable {
                return InstallMode::ManualFallback {
                    target: UpdateTarget::LinuxX8664Portable,
                    reason: String::from("Install folder is not writable."),
                };
            }
            InstallMode::LinuxPortableTarGz {
                exe_path: exe_path.to_path_buf(),
            }
        }
    }
}

pub fn detect_install_mode() -> InstallMode {
    let Ok(exe_path) = std::env::current_exe() else {
        let target = match std::env::consts::OS {
            "macos" => UpdateTarget::MacosAarch64,
            "windows" => UpdateTarget::WindowsX8664Installer,
            _ => UpdateTarget::LinuxX8664AppImage,
        };
        return InstallMode::ManualFallback {
            target,
            reason: String::from("Could not determine current executable path."),
        };
    };
    let appimage_env = std::env::var_os("APPIMAGE").map(PathBuf::from);
    let has_uninstaller = exe_path
        .parent()
        .is_some_and(|dir| dir.join("uninstall.exe").is_file());
    let check_dir = match std::env::consts::OS {
        "macos" => find_macos_app_bundle(&exe_path)
            .and_then(|b| b.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| exe_path.parent().unwrap_or(Path::new(".")).to_path_buf()),
        _ => appimage_env
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_else(|| exe_path.parent().unwrap_or(Path::new(".")).to_path_buf()),
    };
    let writable = is_dir_writable(&check_dir);
    detect_install_mode_from(
        std::env::consts::OS,
        &exe_path,
        appimage_env.as_deref(),
        has_uninstaller,
        writable,
    )
}

/// Removes leftover `.old` executables and `.rpg-atelier-update-*` staging directories best-effort.
pub fn cleanup_stale_update_artifacts(exe_path: &Path) {
    let mut dirs_to_scan = Vec::new();
    if let Some(exe_dir) = exe_path.parent() {
        let _ = fs::remove_file(exe_dir.join("atelier-app.exe.old"));
        dirs_to_scan.push(exe_dir.to_path_buf());
    }
    if let Some(bundle) = find_macos_app_bundle(exe_path) {
        if let Some(parent) = bundle.parent() {
            dirs_to_scan.push(parent.to_path_buf());
        }
    }
    for dir in dirs_to_scan {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let path = entry.path();
            if name.starts_with(".rpg-atelier-update-") || name.ends_with(".app.old") {
                if path.is_dir() {
                    let _ = fs::remove_dir_all(&path);
                } else {
                    let _ = fs::remove_file(&path);
                }
            } else if name.ends_with(".new") && name.starts_with("atelier-app") {
                let _ = fs::remove_file(&path);
            }
        }
    }
}

#[allow(dead_code)]
fn apply_macos_bundle(
    app_bundle: &Path,
    verified_tar_gz: &Path,
    version: &str,
) -> Result<ApplyOutcome, String> {
    let parent = app_bundle
        .parent()
        .ok_or_else(|| String::from("could not resolve parent folder of .app bundle"))?;
    let staging = parent.join(format!(".rpg-atelier-update-{version}"));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .map_err(|e| format!("failed to create update staging directory: {e}"))?;

    let status = Command::new("/usr/bin/tar")
        .arg("-xzf")
        .arg(verified_tar_gz)
        .arg("-C")
        .arg(&staging)
        .status()
        .map_err(|e| format!("failed to invoke tar: {e}"))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("tar extraction failed with exit status {status}"));
    }

    let staged_app = staging.join("RPG Atelier.app");
    if !staged_app.join("Contents/MacOS/atelier-app").is_file() {
        let _ = fs::remove_dir_all(&staging);
        return Err(String::from(
            "extracted archive does not contain RPG Atelier.app/Contents/MacOS/atelier-app",
        ));
    }

    let script = r#"
pid="$1"
staged="$2"
target="$3"
staging_dir="$4"
backup="${target}.old"

i=0
while kill -0 "$pid" 2>/dev/null && [ "$i" -lt 100 ]; do
    sleep 0.1
    i=$((i + 1))
done

rm -rf "$backup"
if [ -e "$target" ]; then
    mv "$target" "$backup" || exit 1
fi
if ! mv "$staged" "$target"; then
    if [ -e "$backup" ]; then
        mv "$backup" "$target"
    fi
    exit 1
fi
rm -rf "$backup" "$staging_dir"
open -n "$target"
"#;

    let pid = std::process::id().to_string();
    Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg("rpg-atelier-updater")
        .arg(&pid)
        .arg(&staged_app)
        .arg(app_bundle)
        .arg(&staging)
        .spawn()
        .map_err(|e| format!("failed to launch update swap helper: {e}"))?;

    Ok(ApplyOutcome::RestartTriggered)
}

#[allow(dead_code)]
fn apply_windows_nsis(verified_installer: &Path) -> Result<ApplyOutcome, String> {
    let mut cmd = Command::new(verified_installer);
    cmd.args(["/S", "/RELAUNCH"]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
        .map_err(|e| format!("failed to launch installer: {e}"))?;
    Ok(ApplyOutcome::RestartTriggered)
}

#[allow(dead_code)]
fn apply_windows_portable_zip(exe_path: &Path, verified_zip: &Path) -> Result<ApplyOutcome, String> {
    let zip_bytes =
        fs::read(verified_zip).map_err(|e| format!("failed to read update zip: {e}"))?;
    let new_exe_bytes = atelier_core::compendium::extract_zip_entry_bounded(
        &zip_bytes,
        "atelier-app.exe",
        MAX_ASSET_BYTES as usize,
    )?;
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| String::from("could not resolve executable directory"))?;
    let new_path = exe_dir.join("atelier-app.exe.new");
    let old_path = exe_dir.join("atelier-app.exe.old");
    let _ = fs::remove_file(&new_path);
    let _ = fs::remove_file(&old_path);
    fs::write(&new_path, &new_exe_bytes)
        .map_err(|e| format!("failed to write staged executable: {e}"))?;

    if let Err(err) = fs::rename(exe_path, &old_path) {
        let _ = fs::remove_file(&new_path);
        return Err(format!("failed to rotate running executable: {err}"));
    }
    if let Err(err) = fs::rename(&new_path, exe_path) {
        let _ = fs::rename(&old_path, exe_path);
        let _ = fs::remove_file(&new_path);
        return Err(format!("failed to move updated executable into place: {err}"));
    }

    Command::new(exe_path)
        .spawn()
        .map_err(|e| format!("failed to relaunch updated executable: {e}"))?;
    Ok(ApplyOutcome::RestartTriggered)
}

#[cfg(unix)]
#[allow(dead_code)]
fn set_executable_mode(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("failed to chmod 0755 '{}': {e}", path.display()))
}

#[cfg(not(unix))]
#[allow(dead_code)]
fn set_executable_mode(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[allow(dead_code)]
fn apply_linux_appimage(
    appimage_path: &Path,
    verified_appimage: &Path,
) -> Result<ApplyOutcome, String> {
    let parent = appimage_path
        .parent()
        .ok_or_else(|| String::from("could not resolve AppImage parent directory"))?;
    let staged = parent.join(".rpg-atelier-update.new");
    let _ = fs::remove_file(&staged);
    fs::copy(verified_appimage, &staged)
        .map_err(|e| format!("failed to stage AppImage: {e}"))?;
    set_executable_mode(&staged)?;
    if let Err(err) = fs::rename(&staged, appimage_path) {
        let _ = fs::remove_file(&staged);
        return Err(format!("failed to replace AppImage: {err}"));
    }
    Command::new(appimage_path)
        .spawn()
        .map_err(|e| format!("failed to relaunch updated AppImage: {e}"))?;
    Ok(ApplyOutcome::RestartTriggered)
}

#[allow(dead_code)]
fn apply_linux_portable_tar_gz(
    exe_path: &Path,
    verified_tar_gz: &Path,
    version: &str,
) -> Result<ApplyOutcome, String> {
    let parent = exe_path
        .parent()
        .ok_or_else(|| String::from("could not resolve executable directory"))?;
    let staging = parent.join(format!(".rpg-atelier-update-{version}"));
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging)
        .map_err(|e| format!("failed to create update staging directory: {e}"))?;

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(verified_tar_gz)
        .arg("-C")
        .arg(&staging)
        .status()
        .map_err(|e| format!("failed to invoke tar: {e}"))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("tar extraction failed with exit status {status}"));
    }

    let extracted = staging
        .join(format!("rpg-atelier-{version}-linux-x86_64"))
        .join("atelier-app");
    if !extracted.is_file() {
        let _ = fs::remove_dir_all(&staging);
        return Err(String::from(
            "extracted archive does not contain expected atelier-app binary",
        ));
    }

    let staged_bin = parent.join("atelier-app.new");
    let _ = fs::remove_file(&staged_bin);
    fs::copy(&extracted, &staged_bin)
        .map_err(|e| format!("failed to stage updated executable: {e}"))?;
    set_executable_mode(&staged_bin)?;
    if let Err(err) = fs::rename(&staged_bin, exe_path) {
        let _ = fs::remove_file(&staged_bin);
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("failed to replace executable: {err}"));
    }
    let _ = fs::remove_dir_all(&staging);
    Command::new(exe_path)
        .spawn()
        .map_err(|e| format!("failed to relaunch updated executable: {e}"))?;
    Ok(ApplyOutcome::RestartTriggered)
}

pub fn stage_and_apply_update(
    mode: &InstallMode,
    verified_asset: &Path,
    version: &str,
) -> ApplyOutcome {
    let result = match mode {
        InstallMode::MacosAppBundle { app_bundle } => {
            apply_macos_bundle(app_bundle, verified_asset, version)
        }
        InstallMode::WindowsNsisInstaller { .. } => apply_windows_nsis(verified_asset),
        InstallMode::WindowsPortableZip { exe_path } => {
            apply_windows_portable_zip(exe_path, verified_asset)
        }
        InstallMode::LinuxAppImage { appimage_path } => {
            apply_linux_appimage(appimage_path, verified_asset)
        }
        InstallMode::LinuxPortableTarGz { exe_path } => {
            apply_linux_portable_tar_gz(exe_path, verified_asset, version)
        }
        InstallMode::ManualFallback { reason, .. } => {
            return ApplyOutcome::ManualFallback {
                asset_path: verified_asset.to_path_buf(),
                reason: reason.clone(),
            };
        }
    };
    match result {
        Ok(outcome) => outcome,
        Err(reason) => ApplyOutcome::ManualFallback {
            asset_path: verified_asset.to_path_buf(),
            reason,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for (name, data) in entries {
            let offset = out.len() as u32;
            let name_bytes = name.as_bytes();
            let crc = 0u32;
            // Local file header
            out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            // Central directory header
            cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&crc.to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(name_bytes);
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&cd);
        // EOCD
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn detects_install_modes_across_os_dev_and_readonly_paths() {
        // macOS
        let mac_app = Path::new("/Applications/RPG Atelier.app/Contents/MacOS/atelier-app");
        assert_eq!(
            detect_install_mode_from("macos", mac_app, None, false, true),
            InstallMode::MacosAppBundle {
                app_bundle: PathBuf::from("/Applications/RPG Atelier.app")
            }
        );
        assert!(!detect_install_mode_from("macos", mac_app, None, false, false).supports_auto_apply());
        assert!(
            !detect_install_mode_from(
                "macos",
                Path::new("/repo/target/debug/atelier-app"),
                None,
                false,
                true
            )
            .supports_auto_apply()
        );

        // Windows
        let win_exe = Path::new("C:\\Users\\alice\\AppData\\Local\\Programs\\RPG Atelier\\atelier-app.exe");
        assert_eq!(
            detect_install_mode_from("windows", win_exe, None, true, true),
            InstallMode::WindowsNsisInstaller {
                exe_path: win_exe.to_path_buf()
            }
        );
        assert_eq!(
            detect_install_mode_from("windows", win_exe, None, false, true),
            InstallMode::WindowsPortableZip {
                exe_path: win_exe.to_path_buf()
            }
        );
        assert!(!detect_install_mode_from("windows", win_exe, None, true, false).supports_auto_apply());

        // Linux
        let lin_exe = Path::new("/opt/rpg-atelier/atelier-app");
        let appimage = Path::new("/home/alice/Applications/RPG-Atelier.AppImage");
        assert_eq!(
            detect_install_mode_from("linux", lin_exe, Some(appimage), false, true),
            InstallMode::LinuxAppImage {
                appimage_path: appimage.to_path_buf()
            }
        );
        assert_eq!(
            detect_install_mode_from("linux", lin_exe, None, false, true),
            InstallMode::LinuxPortableTarGz {
                exe_path: lin_exe.to_path_buf()
            }
        );
        assert!(!detect_install_mode_from("linux", lin_exe, Some(appimage), false, false).supports_auto_apply());
    }

    #[test]
    fn cleans_stale_update_artifacts_and_extracts_bounded_zip_entry() {
        let dir = std::env::temp_dir().join(format!("rpg_atelier_apply_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".rpg-atelier-update-0.2.0")).unwrap();
        fs::create_dir_all(dir.join("RPG Atelier.app.old")).unwrap();
        fs::write(dir.join("atelier-app.exe.old"), b"old").unwrap();
        fs::write(dir.join("atelier-app.new"), b"new").unwrap();
        fs::write(dir.join("keep.txt"), b"keep").unwrap();

        cleanup_stale_update_artifacts(&dir.join("atelier-app.exe"));

        assert!(!dir.join(".rpg-atelier-update-0.2.0").exists());
        assert!(!dir.join("RPG Atelier.app.old").exists());
        assert!(!dir.join("atelier-app.exe.old").exists());
        assert!(!dir.join("atelier-app.new").exists());
        assert!(dir.join("keep.txt").is_file());

        let zip = build_stored_zip(&[("atelier-app.exe", b"new-binary-payload")]);
        let extracted =
            atelier_core::compendium::extract_zip_entry_bounded(&zip, "atelier-app.exe", 1024)
                .unwrap();
        assert_eq!(extracted, b"new-binary-payload");
        assert!(
            atelier_core::compendium::extract_zip_entry_bounded(&zip, "atelier-app.exe", 4).is_err()
        );

        let fallback = stage_and_apply_update(
            &InstallMode::ManualFallback {
                target: UpdateTarget::MacosAarch64,
                reason: String::from("read-only"),
            },
            &dir.join("keep.txt"),
            "0.2.0",
        );
        assert!(matches!(fallback, ApplyOutcome::ManualFallback { .. }));

        let _ = fs::remove_dir_all(&dir);
    }
}
