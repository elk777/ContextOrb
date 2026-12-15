use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;
use tauri::Emitter;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_AUTHOR: &str = "elk777";
pub const APP_REPO_URL: &str = "https://github.com/elk777/ContextOrb";
pub const APP_LICENSE: &str = "MIT";
const GITHUB_LATEST_API: &str = "https://api.github.com/repos/elk777/ContextOrb/releases/latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAboutInfo {
    pub version: String,
    pub author: String,
    pub repo_url: String,
    pub license: String,
    pub platform_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub release_notes: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    pub phase: String, // "downloading" | "done" | "error"
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub pct: u8,
    pub saved_path: Option<String>,
    pub message: Option<String>,
}

pub fn current_platform_label() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "macOS (Apple Silicon)"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "macOS (Intel)"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows (64-bit)"
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        "Linux"
    }
}

pub fn get_about_info() -> AppAboutInfo {
    AppAboutInfo {
        version: APP_VERSION.to_string(),
        author: APP_AUTHOR.to_string(),
        repo_url: APP_REPO_URL.to_string(),
        license: APP_LICENSE.to_string(),
        platform_label: current_platform_label().to_string(),
    }
}

fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let cleaned = raw
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .split('-')
        .next()
        .unwrap_or("");
    let mut parts = cleaned.split('.').map(|s| s.parse::<u64>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

#[derive(Debug, Clone)]
struct AssetCandidate {
    name: String,
    url: String,
    size: u64,
}

fn pick_platform_asset(assets: &[AssetCandidate], os: &str, arch: &str) -> Option<AssetCandidate> {
    let lower_assets: Vec<(String, &AssetCandidate)> = assets
        .iter()
        .map(|a| (a.name.to_lowercase(), a))
        .collect();

    match os {
        "macos" => {
            if arch == "aarch64" {
                lower_assets
                    .iter()
                    .find(|(n, _)| n.ends_with(".dmg") && (n.contains("aarch64") || n.contains("arm64")))
                    .or_else(|| lower_assets.iter().find(|(n, _)| n.ends_with(".dmg") && n.contains("universal")))
                    .map(|(_, a)| (*a).clone())
            } else {
                lower_assets
                    .iter()
                    .find(|(n, _)| n.ends_with(".dmg") && (n.contains("x64") || n.contains("x86_64") || n.contains("intel")))
                    .or_else(|| lower_assets.iter().find(|(n, _)| n.ends_with(".dmg") && n.contains("universal")))
                    .map(|(_, a)| (*a).clone())
            }
        }
        "windows" => lower_assets
            .iter()
            .find(|(n, _)| n.ends_with("-setup.exe") || (n.ends_with(".exe") && n.contains("x64")))
            .or_else(|| lower_assets.iter().find(|(n, _)| n.ends_with(".msi")))
            .or_else(|| lower_assets.iter().find(|(n, _)| n.ends_with(".exe")))
            .map(|(_, a)| (*a).clone()),
        _ => lower_assets
            .iter()
            .find(|(n, _)| n.ends_with(".appimage") || n.ends_with(".deb"))
            .map(|(_, a)| (*a).clone()),
    }
}

fn curl_bin() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "curl.exe"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "/usr/bin/curl"
    }
}

pub fn check_github_update() -> Result<UpdateCheckResult, String> {
    let ua = format!("ContextOrb/{APP_VERSION}");
    let out = Command::new(curl_bin())
        .args([
            "-fsSL",
            "--max-time",
            "12",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: {ua}"),
            GITHUB_LATEST_API,
        ])
        .output()
        .map_err(|e| format!("无法调用系统网络组件检测更新: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if stderr.contains("404") {
            return Err("GitHub 仓库暂未发布正式 Release（若为草稿状态请先 Publish）".into());
        }
        return Err("连接 GitHub 检测更新失败，请检查网络或代理设置".into());
    }

    let body = String::from_utf8_lossy(&out.stdout);
    let json: Value =
        serde_json::from_str(&body).map_err(|e| format!("解析 GitHub Release 响应失败: {e}"))?;

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if tag.is_empty() {
        return Err("未在 GitHub Release 中找到有效版本号".into());
    }
    let latest_clean = tag.trim_start_matches(['v', 'V']).to_string();
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(&format!("{APP_REPO_URL}/releases"))
        .to_string();
    let release_notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(600)
        .collect::<String>();
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut assets = Vec::new();
    if let Some(arr) = json.get("assets").and_then(|v| v.as_array()) {
        for item in arr {
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = item
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let size = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
            if !name.is_empty() && url.starts_with("https://") {
                assets.push(AssetCandidate {
                    name: name.to_string(),
                    url: url.to_string(),
                    size,
                });
            }
        }
    }

    let picked = pick_platform_asset(&assets, std::env::consts::OS, std::env::consts::ARCH);

    Ok(UpdateCheckResult {
        current_version: APP_VERSION.to_string(),
        latest_version: latest_clean.clone(),
        has_update: is_newer_version(APP_VERSION, &latest_clean),
        release_url,
        release_notes,
        asset_name: picked.as_ref().map(|a| a.name.clone()),
        asset_url: picked.as_ref().map(|a| a.url.clone()),
        asset_size: picked.as_ref().map(|a| a.size).unwrap_or(0),
        published_at,
    })
}

pub fn download_update_asset(
    app: &tauri::AppHandle,
    asset_url: &str,
    asset_name: &str,
    expected_size: u64,
) -> Result<String, String> {
    if !asset_url.starts_with("https://github.com/")
        && !asset_url.starts_with("https://objects.githubusercontent.com/")
    {
        return Err("仅允许从 GitHub 官方 Releases 下载安装包".into());
    }
    let safe_name: String = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if safe_name.is_empty() {
        return Err("安装包文件名无效".into());
    }

    let dl_dir: PathBuf = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .ok_or_else(|| "无法定位系统下载目录".to_string())?;
    fs::create_dir_all(&dl_dir).map_err(|e| format!("无法创建下载目录: {e}"))?;

    let final_path = dl_dir.join(&safe_name);
    let part_path = dl_dir.join(format!("{safe_name}.part"));
    let _ = fs::remove_file(&part_path);

    let ua = format!("ContextOrb/{APP_VERSION}");
    let mut child = Command::new(curl_bin())
        .args([
            "-fsSL",
            "--connect-timeout",
            "15",
            "-H",
            &format!("User-Agent: {ua}"),
            "-o",
            &part_path.to_string_lossy(),
            asset_url,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动下载进程: {e}"))?;

    let _ = app.emit(
        "updater:progress",
        UpdateDownloadProgress {
            phase: "downloading".into(),
            downloaded_bytes: 0,
            total_bytes: expected_size,
            pct: 0,
            saved_path: None,
            message: Some(format!("正在下载 {safe_name}…")),
        },
    );

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let _ = fs::remove_file(&part_path);
                    let err_msg = "下载安装包失败或连接中断，请点击「浏览器打开 Release 页」手动下载".to_string();
                    let _ = app.emit(
                        "updater:progress",
                        UpdateDownloadProgress {
                            phase: "error".into(),
                            downloaded_bytes: 0,
                            total_bytes: expected_size,
                            pct: 0,
                            saved_path: None,
                            message: Some(err_msg.clone()),
                        },
                    );
                    return Err(err_msg);
                }
                break;
            }
            Ok(None) => {
                let cur = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
                let pct = if expected_size > 0 {
                    ((cur as f64 / expected_size as f64) * 100.0).min(99.0).round() as u8
                } else {
                    0
                };
                let _ = app.emit(
                    "updater:progress",
                    UpdateDownloadProgress {
                        phase: "downloading".into(),
                        downloaded_bytes: cur,
                        total_bytes: expected_size,
                        pct,
                        saved_path: None,
                        message: None,
                    },
                );
                std::thread::sleep(Duration::from_millis(260));
            }
            Err(e) => {
                let _ = fs::remove_file(&part_path);
                return Err(format!("监控下载进程异常: {e}"));
            }
        }
    }

    let _ = fs::remove_file(&final_path);
    fs::rename(&part_path, &final_path).map_err(|e| format!("保存安装包失败: {e}"))?;
    let final_str = final_path.to_string_lossy().to_string();
    let final_size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(expected_size);

    let _ = app.emit(
        "updater:progress",
        UpdateDownloadProgress {
            phase: "done".into(),
            downloaded_bytes: final_size,
            total_bytes: final_size,
            pct: 100,
            saved_path: Some(final_str.clone()),
            message: Some(format!("下载完成：{safe_name}")),
        },
    );

    Ok(final_str)
}

pub fn open_downloaded_installer(path: &str) -> Result<(), String> {
    if !PathBuf::from(path).is_file() {
        return Err("安装包文件不存在，请重新下载".into());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("无法打开安装包: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", path])
            .spawn()
            .map_err(|e| format!("无法启动安装向导: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("无法打开安装包: {e}"))?;
        Ok(())
    }
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("仅支持打开 http/https 链接".into());
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("无法打开浏览器: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map_err(|e| format!("无法打开浏览器: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("无法打开浏览器: {e}"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.1.0", "1.1.1"));
        assert!(is_newer_version("1.1.0", "2.0.0"));
        assert!(!is_newer_version("1.1.0", "v1.1.0"));
        assert!(!is_newer_version("1.1.0", "v1.0.9"));
    }

    #[test]
    fn selects_platform_specific_release_asset() {
        let assets = vec![
            AssetCandidate {
                name: "ContextOrb_1.2.0_aarch64.dmg".into(),
                url: "https://github.com/elk777/ContextOrb/releases/download/v1.2.0/ContextOrb_1.2.0_aarch64.dmg".into(),
                size: 8_500_000,
            },
            AssetCandidate {
                name: "ContextOrb_1.2.0_x64.dmg".into(),
                url: "https://github.com/elk777/ContextOrb/releases/download/v1.2.0/ContextOrb_1.2.0_x64.dmg".into(),
                size: 8_800_000,
            },
            AssetCandidate {
                name: "ContextOrb_1.2.0_x64-setup.exe".into(),
                url: "https://github.com/elk777/ContextOrb/releases/download/v1.2.0/ContextOrb_1.2.0_x64-setup.exe".into(),
                size: 6_200_000,
            },
        ];
        assert_eq!(
            pick_platform_asset(&assets, "macos", "aarch64").unwrap().name,
            "ContextOrb_1.2.0_aarch64.dmg"
        );
        assert_eq!(
            pick_platform_asset(&assets, "macos", "x86_64").unwrap().name,
            "ContextOrb_1.2.0_x64.dmg"
        );
        assert_eq!(
            pick_platform_asset(&assets, "windows", "x86_64").unwrap().name,
            "ContextOrb_1.2.0_x64-setup.exe"
        );
    }
}
