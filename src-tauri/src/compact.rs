use crate::models::CompactResult;

#[cfg(target_os = "macos")]
pub fn trigger_auto_compact(
    _host_cli: &str,
    project_name: &str,
    command: &str,
    host_app_pid: Option<u32>,
    host_app_name: Option<&str>,
) -> CompactResult {
    use std::process::Command;

    let Some(pid) = host_app_pid else {
        return CompactResult {
            ok: false,
            method: "clipboard_fallback".into(),
            message: format!(
                "未检测到 {project_name} 的活跃终端窗口，已复制 {command} 到剪贴板"
            ),
            needs_permission: false,
        };
    };

    let safe_cmd = command.replace('\\', "\\\\").replace('"', "\\\"");
    let safe_proj = project_name.replace('\\', "\\\\").replace('"', "\\\"");
    let display_app = host_app_name.unwrap_or("目标终端");

    // 1. Focus the exact host GUI process by UNIX PID (works for CLI-Manager, Warp, Ghostty,
    //    Cursor, iTerm2, ChatGPT, or any custom terminal — zero hardcoded whitelist).
    // 2. If the app has multiple windows, raise the one whose title matches project_name.
    // 3. Paste command via Cmd+V (immune to Chinese IME turning '/' into '、') + press Return,
    //    preserving the previous text clipboard.
    let script = format!(
        r#"
        set prevClip to ""
        set hadTextClip to false
        try
            set prevClip to (the clipboard as text)
            set hadTextClip to true
        end try

        tell application "System Events"
            if not (exists (first process whose unix id is {pid})) then
                error "PROCESS_GONE"
            end if
            set targetProc to first process whose unix id is {pid}
            set procName to name of targetProc
            set frontmost of targetProc to true
            if "{safe_proj}" is not "" then
                try
                    repeat with w in windows of targetProc
                        if (name of w) contains "{safe_proj}" then
                            perform action "AXRaise" of w
                            exit repeat
                        end if
                    end repeat
                end try
            end if
        end tell

        delay 0.22
        set the clipboard to "{safe_cmd}"
        tell application "System Events"
            keystroke "v" using command down
            delay 0.10
            key code 36
        end tell

        if hadTextClip then
            delay 0.15
            try
                set the clipboard to prevClip
            end try
        end if
        return "ok:" & procName
        "#
    );

    match Command::new("osascript").arg("-e").arg(&script).output() {
        Ok(out) if out.status.success() => CompactResult {
            ok: true,
            method: "auto_injected".into(),
            message: format!("已自动向 {display_app} ({project_name}) 发送 {command}"),
            needs_permission: false,
        },
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            let perm = err.contains("1002")
                || err.contains("辅助功能")
                || err.contains("not allowed to send keystrokes")
                || err.contains("not allowed assistive access");
            let gone = err.contains("PROCESS_GONE");
            CompactResult {
                ok: false,
                method: "clipboard_fallback".into(),
                message: if perm {
                    format!(
                        "请在「辅助功能」允许 ContextOrb（更新新版后需先「−」删除旧项再「+」重加）；已复制 {command}"
                    )
                } else if gone {
                    format!("目标终端 ({display_app}) 已关闭，已复制 {command} 到剪贴板")
                } else {
                    format!("自动键入 {display_app} 未成功，已复制 {command} 到剪贴板")
                },
                needs_permission: perm,
            }
        }
        Err(_) => CompactResult {
            ok: false,
            method: "clipboard_fallback".into(),
            message: format!("无法调用系统自动化，已复制 {command} 到剪贴板"),
            needs_permission: false,
        },
    }
}

#[cfg(not(target_os = "macos"))]
pub fn trigger_auto_compact(
    _host_cli: &str,
    _project_name: &str,
    command: &str,
    _host_app_pid: Option<u32>,
    _host_app_name: Option<&str>,
) -> CompactResult {
    CompactResult {
        ok: false,
        method: "clipboard_fallback".into(),
        message: format!("已复制 {command} 到剪贴板，请在目标终端按回车执行"),
        needs_permission: false,
    }
}
