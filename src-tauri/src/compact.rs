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
            key code 9 using command down
            delay 0.12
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

/// Focus the host terminal/client window and paste a multi-line prompt via native macOS
/// LaunchServices + CoreGraphics (CGWindowList + CGEvent mouse click + CGEvent Cmd+V + Return).
/// Requires ONLY Accessibility permission (zero AppleScript / System Events Automation dependency,
/// 100% immune to Chinese IME).
#[cfg(target_os = "macos")]
mod mac_cg {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Copy, Clone, Debug)]
    pub struct CGPoint {
        pub x: f64,
        pub y: f64,
    }

    const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
    const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreateMouseEvent(
            source: *const c_void,
            mouse_type: u32,
            mouse_cursor_position: CGPoint,
            mouse_button: u32,
        ) -> *mut c_void;
        fn CGEventCreateKeyboardEvent(
            source: *const c_void,
            virtual_key: u16,
            key_down: bool,
        ) -> *mut c_void;
        fn CGEventSetFlags(event: *mut c_void, flags: u64);
        fn CGEventPost(tap: u32, event: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *const c_void);
    }

    pub fn is_accessibility_trusted() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    pub fn left_click(x: f64, y: f64) {
        let pt = CGPoint { x, y };
        unsafe {
            let down = CGEventCreateMouseEvent(std::ptr::null(), K_CG_EVENT_LEFT_MOUSE_DOWN, pt, 0);
            if !down.is_null() {
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            let up = CGEventCreateMouseEvent(std::ptr::null(), K_CG_EVENT_LEFT_MOUSE_UP, pt, 0);
            if !up.is_null() {
                CGEventPost(K_CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }
        }
    }

    pub fn key_tap(keycode: u16, with_cmd: bool) {
        unsafe {
            let down = CGEventCreateKeyboardEvent(std::ptr::null(), keycode, true);
            if !down.is_null() {
                if with_cmd {
                    CGEventSetFlags(down, K_CG_EVENT_FLAG_MASK_COMMAND);
                }
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CFRelease(down);
            }
            std::thread::sleep(std::time::Duration::from_millis(35));
            let up = CGEventCreateKeyboardEvent(std::ptr::null(), keycode, false);
            if !up.is_null() {
                if with_cmd {
                    CGEventSetFlags(up, K_CG_EVENT_FLAG_MASK_COMMAND);
                }
                CGEventPost(K_CG_HID_EVENT_TAP, up);
                CFRelease(up);
            }
        }
    }

    /// Query the largest on-screen normal window rect (x, y, w, h) owned by `pid`
    /// using Python/Quartz or swift? No external interpreter needed: use `osascript`
    /// JXA ObjC bridge to CoreGraphics `CGWindowListCopyWindowInfo` (zero Accessibility/System Events needed!).
    pub fn find_window_bounds_for_pid(pid: u32) -> Option<(f64, f64, f64, f64)> {
        use std::process::Command;
        let jxa = format!(
            r#"
ObjC.import('CoreGraphics');
const raw = $.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly, $.kCGNullWindowID);
const list = ObjC.deepUnwrap(ObjC.castRefToObject(raw));
let best = null;
let bestArea = 0;
for (const w of list) {{
  if (w.kCGWindowOwnerPID === {pid} && w.kCGWindowLayer === 0 && w.kCGWindowBounds) {{
    const b = w.kCGWindowBounds;
    const area = (b.Width || 0) * (b.Height || 0);
    if (area > bestArea && b.Width > 120 && b.Height > 120) {{
      bestArea = area;
      best = b;
    }}
  }}
}}
best ? `${{best.X}},${{best.Y}},${{best.Width}},${{best.Height}}` : '';
"#
        );
        let out = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", &jxa])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let nums: Vec<f64> = s
            .split(',')
            .filter_map(|p| p.trim().parse::<f64>().ok())
            .collect();
        if nums.len() == 4 {
            Some((nums[0], nums[1], nums[2], nums[3]))
        } else {
            None
        }
    }
}

#[cfg(target_os = "macos")]
fn append_dispatch_log(line: &str) {
    use std::io::Write;
    if let Some(home) = dirs::home_dir() {
        let dir = home.join(".elk-monitor");
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("iq_dispatch.log"))
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

#[cfg(target_os = "macos")]
pub fn send_prompt_to_host(
    _host_cli: &str,
    project_name: &str,
    prompt_text: &str,
    host_app_pid: Option<u32>,
    host_app_name: Option<&str>,
) -> CompactResult {
    use std::io::Write;
    use std::process::{Command, Stdio};

    // Always place UTF-8 prompt onto clipboard via pbcopy with explicit UTF-8 locale
    if let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .stdin(Stdio::piped())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(prompt_text.as_bytes());
        }
        let _ = child.wait();
    }

    let Some(pid) = host_app_pid else {
        return CompactResult {
            ok: false,
            method: "clipboard_fallback".into(),
            message: format!(
                "未检测到 {project_name} 的活跃窗口，已将测试指令复制到剪贴板，请手动粘贴回车（后台将自动监听结果）"
            ),
            needs_permission: false,
        };
    };

    let display_app = host_app_name.unwrap_or("目标终端");
    let trusted = mac_cg::is_accessibility_trusted();
    if !trusted {
        append_dispatch_log(&format!(
            "pid={pid} app={display_app} trusted=false -> permission needed"
        ));
        return CompactResult {
            ok: false,
            method: "clipboard_fallback".into(),
            message: "ContextOrb 尚未获得 macOS「辅助功能」信任（覆盖安装新版后需在系统设置→隐私与安全性→辅助功能里先「−」删旧项再「+」重加）；已复制指令到剪贴板".into(),
            needs_permission: true,
        };
    }

    // Step 1: Activate target host app natively via LaunchServices (zero System Events Automation TCC needed)
    if let Some(app_name) = host_app_name.filter(|s| !s.trim().is_empty()) {
        let _ = Command::new("/usr/bin/open").args(["-a", app_name]).output();
    }
    std::thread::sleep(std::time::Duration::from_millis(260));

    // Step 2: Query exact on-screen window bounds via CGWindowList and click lower-center
    // of the terminal canvas with a real CoreGraphics mouse event so xterm.js regains DOM focus.
    let bounds = mac_cg::find_window_bounds_for_pid(pid);
    append_dispatch_log(&format!(
        "pid={pid} app={display_app} trusted=true bounds={bounds:?}"
    ));
    if let Some((wx, wy, ww, wh)) = bounds {
        let cx = wx + ww * 0.58;
        let cy = wy + wh * 0.65;
        mac_cg::left_click(cx, cy);
        std::thread::sleep(std::time::Duration::from_millis(180));
    }

    // Step 3: Send hardware-level CoreGraphics Cmd+V (keycode 9) + Return (keycode 36)
    // 100% immune to Chinese IME and requires zero AppleScript / System Events permission!
    mac_cg::key_tap(9, true);
    std::thread::sleep(std::time::Duration::from_millis(380));
    mac_cg::key_tap(36, false);

    CompactResult {
        ok: true,
        method: "auto_injected".into(),
        message: format!("已向 {display_app} ({project_name}) 发出原会话子代理测试指令，正在核验送达…"),
        needs_permission: false,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn send_prompt_to_host(
    _host_cli: &str,
    _project_name: &str,
    _prompt_text: &str,
    _host_app_pid: Option<u32>,
    _host_app_name: Option<&str>,
) -> CompactResult {
    CompactResult {
        ok: false,
        method: "clipboard_fallback".into(),
        message: "已复制测试指令到剪贴板，请在目标会话粘贴回车（后台会自动监听结果）".into(),
        needs_permission: false,
    }
}
