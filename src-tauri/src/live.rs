use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostAppInfo {
    pub pid: u32,
    pub name: String,
}

#[derive(Debug, Default, Clone)]
pub struct LiveProcessInfo {
    /// Active normalized CWDs per host_cli ("claude" | "codex" | "antigravity" | "deepseek")
    pub live_cwds: HashMap<String, HashSet<String>>,
    /// How many live processes of (host_cli, normalized_cwd) are currently running (supports multi-tab same-project)
    pub live_cwd_counts: HashMap<(String, String), usize>,
    /// Total live process count per host_cli (used as fallback quota when OS cannot read CWD / open handles)
    pub active_cli_counts: HashMap<String, usize>,
    /// Exact session IDs / file stems explicitly held open or passed via --resume
    pub live_session_ids: HashMap<String, HashSet<String>>,
    /// Exact open rollout/transcript file paths
    pub live_files: HashSet<PathBuf>,
    /// Map from Antigravity conv_id -> live process CWD (to display real project name)
    pub agy_conv_cwds: HashMap<String, String>,
    /// Exact session/conversation ID -> resolved host GUI app (pid + display name)
    pub session_host_apps: HashMap<String, HostAppInfo>,
    /// Exact (host_cli, normalized_cwd) -> resolved host GUI app
    pub cwd_host_apps: HashMap<(String, String), HostAppInfo>,
    /// Fallback host_cli -> resolved host GUI app
    pub cli_host_apps: HashMap<String, HostAppInfo>,
    /// Whether OS process inspection succeeded
    pub detection_available: bool,
}

/// Normalize any Unix or Windows filesystem path into a canonical lowercase forward-slash key
/// for reliable cross-platform CWD matching (`\\?\C:\Users\Dev\Proj\` -> `c:/users/dev/proj`).
pub fn normalize_cwd_key(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        s = stripped.to_string();
    } else if let Some(stripped) = s.strip_prefix("//?/") {
        s = stripped.to_string();
    }
    s = s.replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') && !s.ends_with(":/") {
        s.pop();
    }
    if s.len() == 3 && s.ends_with(":/") {
        s.pop();
    }
    s.to_lowercase()
}

#[cfg(unix)]
pub fn detect_live_processes() -> LiveProcessInfo {
    use std::process::Command;

    let mut info = LiveProcessInfo::default();
    let Ok(ps_out) = Command::new("ps").args(["-axo", "pid=,ppid=,args="]).output() else {
        return info;
    };
    if !ps_out.status.success() {
        return info;
    }
    info.detection_available = true;

    let stdout = String::from_utf8_lossy(&ps_out.stdout);
    let mut proc_table: HashMap<u32, (u32, String)> = HashMap::new();
    let mut target_pids: Vec<(u32, String, String, Option<String>)> = Vec::new(); // (pid, cli_kind, args, resume_id)

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(3, char::is_whitespace);
        let Some(pid_str) = parts.next() else { continue };
        let rest_after_pid = parts.next().unwrap_or("").trim_start();
        let mut ppid_and_args = if let Some(third) = parts.next() {
            // parts had 3 items, but multiple spaces between pid and ppid can make second empty
            let combined = format!("{rest_after_pid} {third}");
            combined
        } else {
            rest_after_pid.to_string()
        };
        ppid_and_args = ppid_and_args.trim_start().to_string();
        let mut p2 = ppid_and_args.splitn(2, char::is_whitespace);
        let Some(ppid_str) = p2.next() else { continue };
        let args = p2.next().unwrap_or("").trim();

        let Ok(pid) = pid_str.parse::<u32>() else { continue };
        let Ok(ppid) = ppid_str.parse::<u32>() else { continue };
        proc_table.insert(pid, (ppid, args.to_string()));

        let lower = args.to_lowercase();

        // Skip crashpad, electron/chrome renderers, our own monitor, grep, etc.
        if lower.contains("crashpad")
            || lower.contains("elk-monitor")
            || lower.contains("contextorb")
            || lower.contains("aperitif")
            || lower.contains("--type=renderer")
            || lower.contains("--type=gpu-process")
            || lower.contains("--type=utility")
            || lower.contains("skycomputeruseservice")
            || lower.contains("chatgpt for chrome")
        {
            continue;
        }

        let cli_kind = if is_claude_proc(&lower) {
            Some("claude")
        } else if is_codex_proc(&lower) {
            Some("codex")
        } else if is_antigravity_proc(&lower) {
            Some("antigravity")
        } else if is_deepseek_proc(&lower) {
            Some("deepseek")
        } else {
            None
        };

        if let Some(kind) = cli_kind {
            // Check --resume <uuid> for Claude/Codex
            let resume_id = extract_resume_arg(args);
            if let Some(ref rid) = resume_id {
                info.live_session_ids
                    .entry(kind.to_string())
                    .or_default()
                    .insert(rid.clone());
            }
            target_pids.push((pid, kind.to_string(), args.to_string(), resume_id));
        }
    }

    for (pid_num, kind, _args, resume_id) in target_pids {
        let pid = pid_num.to_string();
        *info.active_cli_counts.entry(kind.clone()).or_insert(0) += 1;
        let host_app = resolve_host_app(pid_num, &proc_table)
            .or_else(|| resolve_tmux_host_app(pid_num, &proc_table));

        if let Some(ref app) = host_app {
            info.cli_host_apps.entry(kind.clone()).or_insert_with(|| app.clone());
            if let Some(ref rid) = resume_id {
                info.session_host_apps.insert(rid.clone(), app.clone());
            }
        }

        // 1. Read process CWD via lsof
        let mut proc_cwd: Option<String> = None;
        if let Ok(out) = Command::new("lsof")
            .args(["-a", "-p", &pid, "-d", "cwd", "-Fn"])
            .output()
        {
            for l in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(p) = l.strip_prefix('n') {
                    if !p.is_empty() && p != "/" {
                        proc_cwd = Some(p.to_string());
                        let norm = normalize_cwd_key(p);
                        info.live_cwds
                            .entry(kind.clone())
                            .or_default()
                            .insert(norm.clone());
                        *info
                            .live_cwd_counts
                            .entry((kind.clone(), norm.clone()))
                            .or_insert(0) += 1;
                        if let Some(ref app) = host_app {
                            info.cwd_host_apps.insert((kind.clone(), norm), app.clone());
                        }
                    }
                }
            }
        }

        // 2. Inspect open log files / brain dirs for codex & antigravity
        if kind == "codex" || kind == "antigravity" || kind == "deepseek" {
            if let Ok(out) = Command::new("lsof").args(["-p", &pid, "-Fn"]).output() {
                let mut open_convs: Vec<(i64, String)> = Vec::new();
                for l in String::from_utf8_lossy(&out.stdout).lines() {
                    let Some(p) = l.strip_prefix('n') else {
                        continue;
                    };
                    if kind == "codex"
                        && (p.contains("/.codex/sessions/") || p.contains("rollout-"))
                        && (p.ends_with(".jsonl") || p.ends_with(".jsonl.zst"))
                    {
                        let pb = PathBuf::from(p);
                        if let Some(ref app) = host_app {
                            if let Some(stem) = pb.file_stem().and_then(|s| s.to_str()) {
                                let clean_stem = stem.strip_suffix(".jsonl").unwrap_or(stem);
                                info.session_host_apps
                                    .insert(clean_stem.to_string(), app.clone());
                            }
                        }
                        info.live_files.insert(pb);
                    }
                    if kind == "deepseek" && p.ends_with(".jsonl") {
                        let pb = PathBuf::from(p);
                        if let Some(ref app) = host_app {
                            if let Some(stem) = pb.file_stem().and_then(|s| s.to_str()) {
                                info.session_host_apps.insert(stem.to_string(), app.clone());
                            }
                        }
                        info.live_files.insert(pb);
                    }
                    if kind == "antigravity" && p.contains("/brain/") {
                        if let Some(conv_id) = extract_agy_conv_id(p) {
                            let transcript = PathBuf::from(p)
                                .ancestors()
                                .find(|a| a.file_name().and_then(|s| s.to_str()) == Some(conv_id.as_str()))
                                .map(|d| d.join(".system_generated/logs/transcript.jsonl"));
                            let mtime = transcript
                                .and_then(|tp| std::fs::metadata(tp).ok())
                                .and_then(|m| m.modified().ok())
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_secs() as i64)
                                .unwrap_or(0);
                            if mtime > 0 {
                                open_convs.push((mtime, conv_id));
                            }
                        }
                    }
                }

                // For a live antigravity process, only pick its primary active conversation
                // (most recently updated transcript among its open brain handles, ignoring stale subagents)
                if kind == "antigravity" && !open_convs.is_empty() {
                    open_convs.sort_by(|a, b| b.0.cmp(&a.0));
                    let primary_conv = open_convs[0].1.clone();
                    info.live_session_ids
                        .entry("antigravity".into())
                        .or_default()
                        .insert(primary_conv.clone());
                    if let Some(ref app) = host_app {
                        info.session_host_apps
                            .insert(primary_conv.clone(), app.clone());
                    }
                    if let Some(cwd) = proc_cwd {
                        info.agy_conv_cwds.insert(primary_conv, cwd);
                    }
                }
            }
        }
    }

    info
}

/// Walk up the OS process tree from a live CLI PID to locate its outermost host GUI `.app`
/// (e.g. `CLI-Manager.app`, `Warp.app`, `Ghostty.app`, `Cursor.app`, `iTerm.app`, `ChatGPT.app`).
/// Picking the *outermost* `.app/Contents/MacOS/` ancestor automatically skips internal helpers
/// and daemons like `cli-manager-daemon`, `Cursor Helper.app`, or `CodexCLI.app`.
pub fn resolve_host_app(
    start_pid: u32,
    proc_table: &HashMap<u32, (u32, String)>,
) -> Option<HostAppInfo> {
    let mut visited = HashSet::new();
    let mut cur = start_pid;
    let mut outermost_app: Option<HostAppInfo> = None;
    let mut fallback_non_shell: Option<HostAppInfo> = None;

    while cur > 1 && visited.insert(cur) {
        let Some((ppid, args)) = proc_table.get(&cur) else {
            break;
        };
        if let Some(app_name) = extract_macos_app_bundle_name(args) {
            outermost_app = Some(HostAppInfo {
                pid: cur,
                name: app_name,
            });
        } else if cur != start_pid {
            if let Some(bin_name) = extract_non_shell_binary(args) {
                fallback_non_shell = Some(HostAppInfo {
                    pid: cur,
                    name: bin_name,
                });
            }
        }
        cur = *ppid;
    }

    outermost_app.or(fallback_non_shell)
}

#[cfg(unix)]
fn resolve_tmux_host_app(
    start_pid: u32,
    proc_table: &HashMap<u32, (u32, String)>,
) -> Option<HostAppInfo> {
    // Only invoke tmux if an ancestor is actually a tmux server
    let mut visited = HashSet::new();
    let mut cur = start_pid;
    let mut in_tmux = false;
    while cur > 1 && visited.insert(cur) {
        let Some((ppid, args)) = proc_table.get(&cur) else {
            break;
        };
        let first = args.split_whitespace().next().unwrap_or("").to_lowercase();
        if first == "tmux" || first.ends_with("/tmux") {
            in_tmux = true;
            break;
        }
        cur = *ppid;
    }
    if !in_tmux {
        return None;
    }
    let out = std::process::Command::new("tmux")
        .args(["list-clients", "-F", "#{client_pid}"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Ok(client_pid) = line.trim().parse::<u32>() {
            if let Some(app) = resolve_host_app(client_pid, proc_table) {
                return Some(app);
            }
        }
    }
    None
}

fn extract_macos_app_bundle_name(args: &str) -> Option<String> {
    let lower = args.to_lowercase();
    let marker = ".app/contents/macos/";
    let idx = lower.find(marker)?;
    // Skip nested helper/framework bundles (we want outer .app, or we still match outer on next step)
    let prefix = &args[..idx];
    // Find the last '/' before `.app` to extract the bundle display name
    let start = prefix.rfind('/').map(|i| i + 1).unwrap_or(0);
    let name = prefix[start..].trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn extract_non_shell_binary(args: &str) -> Option<String> {
    let first = args.split_whitespace().next()?.trim_start_matches('-');
    let base = first.rsplit('/').next().unwrap_or(first);
    let low = base.to_lowercase();
    let ignored = [
        "zsh", "bash", "sh", "fish", "dash", "tcsh", "csh", "login", "sshd", "sudo", "su",
        "env", "tmux", "screen", "node", "python", "python3", "launchd",
    ];
    if low.is_empty() || ignored.contains(&low.as_str()) {
        None
    } else {
        Some(base.to_string())
    }
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone)]
pub(crate) struct WinProcRecord {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub exe: String,
    pub cmdline: String,
    pub cwd: Option<String>,
}

#[cfg(any(windows, test))]
fn classify_windows_cli_proc(name: &str, exe: &str, cmdline: &str) -> Option<&'static str> {
    let lower_cmd = cmdline.to_lowercase();
    let lower_exe = exe.to_lowercase();
    let lower_name = name.to_lowercase();
    let stem = lower_name
        .trim_end_matches(".exe")
        .trim_end_matches(".cmd")
        .trim_end_matches(".bat")
        .trim_end_matches(".ps1");

    if lower_cmd.contains("crashpad")
        || lower_cmd.contains("elk-monitor")
        || lower_cmd.contains("contextorb")
        || lower_cmd.contains("aperitif")
        || lower_cmd.contains("--type=renderer")
        || lower_cmd.contains("--type=gpu-process")
        || lower_cmd.contains("--type=utility")
        || matches!(stem, "conhost" | "openconsole" | "contextorb" | "elk-monitor")
    {
        return None;
    }

    if stem == "claude"
        || lower_exe.ends_with("\\claude.exe")
        || lower_exe.ends_with("/claude.exe")
        || (matches!(stem, "node" | "bun" | "deno")
            && (lower_cmd.contains("claude-code")
                || lower_cmd.contains("@anthropic-ai\\claude")
                || lower_cmd.contains("@anthropic-ai/claude")
                || lower_cmd.contains("\\claude\\cli.js")
                || lower_cmd.contains("/claude/cli.js")))
    {
        return Some("claude");
    }

    if stem == "codex"
        || lower_exe.ends_with("\\codex.exe")
        || lower_exe.ends_with("/codex.exe")
        || (matches!(stem, "node" | "bun" | "deno")
            && (lower_cmd.contains("@openai\\codex")
                || lower_cmd.contains("@openai/codex")
                || lower_cmd.contains("\\codex\\bin\\")
                || lower_cmd.contains("/codex/bin/")))
    {
        return Some("codex");
    }

    if stem == "agy"
        || stem == "antigravity"
        || lower_exe.ends_with("\\agy.exe")
        || lower_exe.ends_with("\\antigravity.exe")
        || lower_exe.contains("antigravity-cli")
        || (matches!(stem, "node" | "bun" | "deno") && lower_cmd.contains("antigravity-cli"))
    {
        return Some("antigravity");
    }

    if stem == "deepseek"
        || lower_exe.ends_with("\\deepseek.exe")
        || (matches!(stem, "node" | "bun" | "python" | "python3")
            && lower_cmd.contains("deepseek-cli"))
    {
        return Some("deepseek");
    }

    None
}

#[cfg(any(windows, test))]
fn extract_cwd_arg(args: &str) -> Option<String> {
    let tokens: Vec<&str> = args.split_whitespace().collect();
    for i in 0..tokens.len() {
        if matches!(tokens[i], "--cwd" | "-C" | "--cd" | "--directory" | "--workspace")
            && i + 1 < tokens.len()
        {
            let val = tokens[i + 1].trim_matches(['"', '\'']);
            if !val.is_empty() && !val.starts_with('-') {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(any(windows, test))]
fn resolve_windows_host_app(
    start_pid: u32,
    proc_map: &HashMap<u32, &WinProcRecord>,
) -> Option<HostAppInfo> {
    let ignored = [
        "cmd",
        "powershell",
        "pwsh",
        "conhost",
        "openconsole",
        "wsl",
        "wslhost",
        "bash",
        "sh",
        "zsh",
        "mintty",
        "git-bash",
        "node",
        "bun",
        "deno",
        "python",
        "python3",
        "cli-manager-daemon",
        "daemon",
        "svchost",
        "explorer",
        "wininit",
        "services",
        "csrss",
        "smss",
        "system",
        "claude",
        "codex",
        "agy",
        "antigravity",
        "deepseek",
    ];
    let preferred = [
        "cli-manager",
        "windowsterminal",
        "wt",
        "wezterm-gui",
        "alacritty",
        "warp",
        "cursor",
        "code",
        "windsurf",
        "trae",
        "idea64",
        "webstorm64",
        "goland64",
        "pycharm64",
        "chatgpt",
        "hyper",
        "tabby",
        "electerm",
    ];

    let mut visited = HashSet::new();
    let mut cur = start_pid;
    let mut best_preferred: Option<HostAppInfo> = None;
    let mut fallback: Option<HostAppInfo> = None;

    while cur > 0 && visited.insert(cur) {
        let Some(rec) = proc_map.get(&cur) else {
            break;
        };
        if cur != start_pid {
            let raw_name = rec.name.trim().trim_end_matches(".exe").trim_end_matches(".EXE");
            let low = raw_name.to_lowercase();
            if !low.is_empty() && !ignored.contains(&low.as_str()) {
                let candidate = HostAppInfo {
                    pid: rec.pid,
                    name: raw_name.to_string(),
                };
                if preferred.contains(&low.as_str()) {
                    best_preferred = Some(candidate);
                } else if fallback.is_none() {
                    fallback = Some(candidate);
                }
            }
        }
        cur = rec.ppid;
    }

    best_preferred.or(fallback)
}

#[cfg(any(windows, test))]
pub(crate) fn build_windows_live_info(procs: &[WinProcRecord]) -> LiveProcessInfo {
    let mut info = LiveProcessInfo {
        detection_available: true,
        ..Default::default()
    };

    let proc_map: HashMap<u32, &WinProcRecord> = procs.iter().map(|p| (p.pid, p)).collect();
    let mut matched: Vec<(&WinProcRecord, &'static str)> = Vec::new();
    let mut matched_pids: HashMap<u32, &'static str> = HashMap::new();

    for rec in procs {
        if let Some(kind) = classify_windows_cli_proc(&rec.name, &rec.exe, &rec.cmdline) {
            matched.push((rec, kind));
            matched_pids.insert(rec.pid, kind);
        }
    }

    // Deduplicate wrapper parent -> child of the same CLI kind (e.g., claude.exe spawning node.exe claude)
    let parent_wrappers: HashSet<u32> = matched
        .iter()
        .filter_map(|(rec, kind)| {
            if matched_pids.get(&rec.ppid) == Some(kind) {
                Some(rec.ppid)
            } else {
                None
            }
        })
        .collect();

    for (rec, kind) in matched {
        if parent_wrappers.contains(&rec.pid) {
            continue;
        }
        let kind_str = kind.to_string();
        *info.active_cli_counts.entry(kind_str.clone()).or_insert(0) += 1;

        let host_app = resolve_windows_host_app(rec.pid, &proc_map);
        if let Some(ref app) = host_app {
            info.cli_host_apps
                .entry(kind_str.clone())
                .or_insert_with(|| app.clone());
        }

        if let Some(rid) = extract_resume_arg(&rec.cmdline) {
            info.live_session_ids
                .entry(kind_str.clone())
                .or_default()
                .insert(rid.clone());
            if let Some(ref app) = host_app {
                info.session_host_apps.insert(rid, app.clone());
            }
        }

        let cwd_opt = rec
            .cwd
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .or_else(|| extract_cwd_arg(&rec.cmdline));

        if let Some(cwd_raw) = cwd_opt {
            let norm = normalize_cwd_key(&cwd_raw);
            if !norm.is_empty() && norm != "/" {
                info.live_cwds
                    .entry(kind_str.clone())
                    .or_default()
                    .insert(norm.clone());
                *info
                    .live_cwd_counts
                    .entry((kind_str.clone(), norm.clone()))
                    .or_insert(0) += 1;
                if let Some(ref app) = host_app {
                    info.cwd_host_apps
                        .insert((kind_str.clone(), norm), app.clone());
                }
            }
        }
    }

    info
}

#[cfg(windows)]
pub fn detect_live_processes() -> LiveProcessInfo {
    use sysinfo::{ProcessRefreshKind, RefreshKind, System, UpdateKind};

    let refresh = ProcessRefreshKind::nothing()
        .with_cmd(UpdateKind::Always)
        .with_cwd(UpdateKind::Always)
        .with_exe(UpdateKind::Always);
    let sys = System::new_with_specifics(RefreshKind::nothing().with_processes(refresh));

    let records: Vec<WinProcRecord> = sys
        .processes()
        .values()
        .map(|p| {
            let cmdline = p
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            WinProcRecord {
                pid: p.pid().as_u32(),
                ppid: p.parent().map(|pp| pp.as_u32()).unwrap_or(0),
                name: p.name().to_string_lossy().to_string(),
                exe: p
                    .exe()
                    .map(|e| e.to_string_lossy().to_string())
                    .unwrap_or_default(),
                cmdline,
                cwd: p.cwd().map(|c| c.to_string_lossy().to_string()),
            }
        })
        .collect();

    build_windows_live_info(&records)
}

#[cfg(all(not(unix), not(windows)))]
pub fn detect_live_processes() -> LiveProcessInfo {
    LiveProcessInfo::default()
}

fn is_claude_proc(lower: &str) -> bool {
    let first_tok = lower.split_whitespace().next().unwrap_or("");
    first_tok == "claude" || first_tok.ends_with("/claude")
}

fn is_codex_proc(lower: &str) -> bool {
    let first_tok = lower.split_whitespace().next().unwrap_or("");
    first_tok == "codex"
        || first_tok.ends_with("/codex")
        || lower.contains("codexcli.app/contents/macos/codex")
}

fn is_antigravity_proc(lower: &str) -> bool {
    let first_tok = lower.split_whitespace().next().unwrap_or("");
    first_tok == "agy"
        || first_tok.ends_with("/agy")
        || first_tok == "antigravity"
        || first_tok.ends_with("/antigravity")
        || lower.contains("/antigravity-cli/")
}

fn is_deepseek_proc(lower: &str) -> bool {
    let first_tok = lower.split_whitespace().next().unwrap_or("");
    first_tok == "deepseek" || first_tok.ends_with("/deepseek")
}

fn extract_resume_arg(args: &str) -> Option<String> {
    let tokens: Vec<&str> = args.split_whitespace().collect();
    for i in 0..tokens.len() {
        if (tokens[i] == "--resume" || tokens[i] == "-r") && i + 1 < tokens.len() {
            let val = tokens[i + 1];
            if !val.starts_with('-') && val.len() >= 6 {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn extract_agy_conv_id(path: &str) -> Option<String> {
    let idx = path.find("/brain/")?;
    let after = &path[idx + "/brain/".len()..];
    let seg = after.split('/').next()?;
    if seg.len() >= 8 {
        Some(seg.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_claude_resume_id() {
        let args = "claude --resume 2dba54c7-4c50-4c8c-8690-a32154114952 --settings foo.json";
        assert_eq!(
            extract_resume_arg(args).as_deref(),
            Some("2dba54c7-4c50-4c8c-8690-a32154114952")
        );
    }

    #[test]
    fn extracts_antigravity_conv_id() {
        let p = "/Users/dev/.gemini/antigravity-cli/brain/acf00624-7603-41de-b465-a3e89f0ee92f/scratch";
        assert_eq!(
            extract_agy_conv_id(p).as_deref(),
            Some("acf00624-7603-41de-b465-a3e89f0ee92f")
        );
    }

    #[test]
    fn resolves_outermost_host_app_skipping_helper_daemon() {
        let mut table = HashMap::new();
        table.insert(
            45546,
            (1, "/Applications/CLI-Manager.app/Contents/MacOS/cli-manager".into()),
        );
        table.insert(
            45551,
            (45546, "/Applications/CLI-Manager.app/Contents/MacOS/cli-manager-daemon".into()),
        );
        table.insert(48758, (45551, "zsh -l".into()));
        table.insert(
            48771,
            (48758, "/opt/homebrew/Caskroom/antigravity-cli/1.5/antigravity-cli".into()),
        );

        let app = resolve_host_app(48771, &table).expect("should find CLI-Manager");
        assert_eq!(app.pid, 45546);
        assert_eq!(app.name, "CLI-Manager");
    }

    #[test]
    fn resolves_chatgpt_host_skipping_nested_codex_bundle() {
        let mut table = HashMap::new();
        table.insert(16626, (1, "/Applications/ChatGPT.app/Contents/MacOS/ChatGPT".into()));
        table.insert(
            16990,
            (16626, "/Applications/ChatGPT.app/Contents/Frameworks/Codex Framework.framework/XPC".into()),
        );
        table.insert(
            17090,
            (16990, "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex".into()),
        );

        let app = resolve_host_app(17090, &table).expect("should find ChatGPT");
        assert_eq!(app.pid, 16626);
        assert_eq!(app.name, "ChatGPT");
    }

    #[test]
    fn normalizes_windows_and_unix_cwds() {
        assert_eq!(
            normalize_cwd_key(r"\\?\C:\Users\elk\MyProject\"),
            "c:/users/elk/myproject"
        );
        assert_eq!(
            normalize_cwd_key("c:/Users/elk/MyProject"),
            "c:/users/elk/myproject"
        );
        assert_eq!(
            normalize_cwd_key("/Users/elk/elk-monitor/"),
            "/users/elk/elk-monitor"
        );
    }

    #[test]
    fn detects_multiple_windows_cli_manager_tasks() {
        let procs = vec![
            WinProcRecord {
                pid: 1000,
                ppid: 4,
                name: "CLI-Manager.exe".into(),
                exe: r"C:\Program Files\CLI-Manager\CLI-Manager.exe".into(),
                cmdline: r#""C:\Program Files\CLI-Manager\CLI-Manager.exe""#.into(),
                cwd: Some(r"C:\Program Files\CLI-Manager".into()),
            },
            WinProcRecord {
                pid: 1010,
                ppid: 1000,
                name: "cli-manager-daemon.exe".into(),
                exe: r"C:\Program Files\CLI-Manager\cli-manager-daemon.exe".into(),
                cmdline: "cli-manager-daemon.exe".into(),
                cwd: None,
            },
            // Task 1: Claude via Node.js in Project A
            WinProcRecord {
                pid: 2001,
                ppid: 1010,
                name: "node.exe".into(),
                exe: r"C:\Program Files\nodejs\node.exe".into(),
                cmdline: r#"node.exe C:\Users\elk\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js"#.into(),
                cwd: Some(r"\\?\D:\work\proj-alpha\".into()),
            },
            // Task 2: Codex native exe in Project B
            WinProcRecord {
                pid: 2002,
                ppid: 1010,
                name: "codex.exe".into(),
                exe: r"C:\Users\elk\.cargo\bin\codex.exe".into(),
                cmdline: "codex.exe".into(),
                cwd: Some(r"D:\work\proj-beta".into()),
            },
            // Task 3: Antigravity CLI in Project C
            WinProcRecord {
                pid: 2003,
                ppid: 1010,
                name: "agy.exe".into(),
                exe: r"C:\Users\elk\bin\agy.exe".into(),
                cmdline: "agy.exe".into(),
                cwd: Some(r"D:\work\proj-gamma".into()),
            },
        ];

        let info = build_windows_live_info(&procs);
        assert!(info.detection_available);
        assert_eq!(info.active_cli_counts.get("claude"), Some(&1));
        assert_eq!(info.active_cli_counts.get("codex"), Some(&1));
        assert_eq!(info.active_cli_counts.get("antigravity"), Some(&1));
        assert!(info
            .live_cwds
            .get("claude")
            .unwrap()
            .contains("d:/work/proj-alpha"));
        assert!(info
            .live_cwds
            .get("codex")
            .unwrap()
            .contains("d:/work/proj-beta"));
        assert!(info
            .live_cwds
            .get("antigravity")
            .unwrap()
            .contains("d:/work/proj-gamma"));
        assert_eq!(
            info.cwd_host_apps
                .get(&("claude".into(), "d:/work/proj-alpha".into()))
                .map(|a| a.name.as_str()),
            Some("CLI-Manager")
        );
    }
}
