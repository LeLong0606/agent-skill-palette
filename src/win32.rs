//! Win32 integration: single-instance mutex, RegisterHotKey, System Tray,
//! HKCU Startup toggle, Orca.exe foreground detection, and safe clipboard peek/paste.

use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HMODULE, HWND, LPARAM, LRESULT,
    POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::HBRUSH;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, CreateMutexW, GetCurrentThreadId, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    SendInput, UnregisterHotKey, VK_C, VK_CONTROL, VK_HOME, VK_RETURN, VK_RIGHT, VK_SHIFT,
    VK_TAB, VK_V,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, HICON, IDI_APPLICATION, LoadIconW, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOW,
    SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage, WM_APP,
    WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_RBUTTONUP, WNDCLASSW,
};

const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

const WM_TRAYICON: u32 = WM_APP + 1;
const HOTKEY_ID: i32 = 1;

const CMD_OPEN_PICKER: usize = 1001;
const CMD_TOGGLE_STARTUP: usize = 1002;
const CMD_RELOAD_SKILLS: usize = 1003;
const CMD_OPEN_CONFIG: usize = 1004;
const CMD_EXIT: usize = 1005;

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "AgentSkillPalette";

pub const APP_TRAY_TOOLTIP: &str = "Agent Skill Palette (Alt+M) · by Lê Long";

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

fn load_app_icon(hinstance: HMODULE) -> HICON {
    // Resource ID 1 is embedded by winresource in build.rs; fall back cleanly in tests/dev runs.
    let custom = unsafe { LoadIconW(hinstance, std::ptr::without_provenance::<u16>(1)) };
    if !custom.is_null() {
        custom
    } else {
        unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }
    }
}

pub fn shutdown_tray() {
    let raw = TRAY_HWND.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            PostMessageW(raw as HWND, WM_DESTROY, 0, 0);
        }
    }
}

/// Ask Windows 11 DWM to clip the active popup window to native 8px rounded corners,
/// eliminating black triangular swapchain artifacts outside the border.
pub fn apply_dwm_rounded_corners_to_foreground() {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return;
    }
    let pref: u32 = DWMWCP_ROUND as u32;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Win32Event {
    OpenPicker {
        target_hwnd: isize,
        detected_prefix: Option<char>,
        detected_skill: Option<String>,
        anchor: (i32, i32),
    },
    OpenManualPicker,
    ReloadIndex,
    Quit,
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub struct SingleInstanceMutex {
    handle: HANDLE,
    pub already_running: bool,
}

impl SingleInstanceMutex {
    pub fn acquire(name: &str) -> Self {
        let wide = to_wide(name);
        let handle = unsafe { CreateMutexW(null(), 0, wide.as_ptr()) };
        let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        Self {
            handle,
            already_running,
        }
    }
}

impl Drop for SingleInstanceMutex {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = null_mut();
        }
    }
}

pub fn parse_hotkey(spec: &str) -> (u32, u32) {
    let mut mods = MOD_NOREPEAT;
    let mut vk: u32 = 0;

    for raw in spec.split('+') {
        let part = raw.trim().to_ascii_uppercase();
        if part.is_empty() {
            continue;
        }
        match part.as_str() {
            "ALT" | "MENU" => mods |= MOD_ALT,
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "SHIFT" => mods |= MOD_SHIFT,
            "WIN" | "SUPER" => mods |= MOD_WIN,
            "SPACE" => vk = 0x20,
            _ if part.len() == 1 => {
                let b = part.as_bytes()[0];
                if b.is_ascii_uppercase() || b.is_ascii_digit() {
                    vk = b as u32;
                }
            }
            _ if part.starts_with('F') => {
                if let Ok(n) = part[1..].parse::<u32>()
                    && (1..=24).contains(&n)
                {
                    vk = 0x6F + n;
                }
            }
            _ => {}
        }
    }

    if vk == 0 {
        (MOD_ALT | MOD_NOREPEAT, b'M' as u32)
    } else {
        (mods, vk)
    }
}

pub fn is_startup_enabled() -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(RUN_VALUE_NAME);
    let mut hkey: HKEY = null_mut();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if status != 0 {
        return false;
    }
    let exists = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        ) == 0
    };
    unsafe {
        RegCloseKey(hkey);
    }
    exists
}

pub fn set_startup_enabled(enable: bool) -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(RUN_VALUE_NAME);
    let mut hkey: HKEY = null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) };
    if status != 0 {
        return false;
    }

    let ok = if enable {
        let exe = match std::env::current_exe() {
            Ok(p) => format!("\"{}\"", p.display()),
            Err(_) => {
                unsafe { RegCloseKey(hkey) };
                return false;
            }
        };
        let wide_exe = to_wide(&exe);
        let byte_len = (wide_exe.len() * 2) as u32;
        unsafe {
            RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                wide_exe.as_ptr() as *const u8,
                byte_len,
            ) == 0
        }
    } else {
        unsafe { RegDeleteValueW(hkey, val_name.as_ptr()) == 0 }
    };

    unsafe {
        RegCloseKey(hkey);
    }
    ok
}

pub fn open_file_in_shell(path: &Path) {
    let verb = to_wide("open");
    let file = to_wide(&path.to_string_lossy());
    unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOW,
        );
    }
}

pub fn get_foreground_window_and_process() -> (isize, String) {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return (0, String::new());
    }
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 {
        return (hwnd as isize, String::new());
    }

    let proc_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if proc_handle.is_null() {
        return (hwnd as isize, String::new());
    }

    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut size) };
    unsafe {
        CloseHandle(proc_handle);
    }
    if ok == 0 {
        return (hwnd as isize, String::new());
    }
    let full = std::ffi::OsString::from_wide(&buf[..size as usize])
        .to_string_lossy()
        .to_string();
    let exe = full.rsplit('\\').next().unwrap_or("").to_string();
    (hwnd as isize, exe)
}

fn get_window_title(hwnd: isize) -> String {
    if hwnd == 0 {
        return String::new();
    }
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd as HWND, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// Infer `/` or `$` only from explicit agent keywords in the focused window/tab title.
/// Does not hardcode `Orca.exe => '/'` so Orca's integrated terminal respects saved `invoke_prefix`.
pub fn infer_prefix_from_window(_exe: &str, title: &str) -> Option<char> {
    let t = title.to_ascii_lowercase();
    if t.contains("codex") {
        Some('$')
    } else if t.contains("claude") || t.contains("antigravity") {
        Some('/')
    } else {
        None
    }
}

pub fn get_window_rect(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    if hwnd == 0 {
        return None;
    }
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe { GetWindowRect(hwnd as HWND, &mut rect) };
    if ok != 0 {
        Some((rect.left, rect.top, rect.right, rect.bottom))
    } else {
        None
    }
}

pub fn get_cursor_pos() -> (i32, i32) {
    let mut pt = POINT { x: 200, y: 200 };
    unsafe {
        GetCursorPos(&mut pt);
    }
    (pt.x, pt.y)
}

pub fn compute_anchor(hwnd: isize) -> (i32, i32) {
    let (cx, cy) = get_cursor_pos();
    if let Some((left, top, right, bottom)) = get_window_rect(hwnd) {
        if cx >= left && cx <= right && cy >= top && cy <= bottom {
            let x = (cx - 180).max(left + 20);
            let y = (cy - 180).min(bottom - 450).max(top + 20);
            return (x, y);
        }
        let x = left + ((right - left - 680) / 2).max(20);
        let y = (bottom - 480).max(top + 40);
        return (x, y);
    }
    (cx, cy)
}

fn open_clipboard_retry() -> bool {
    for _ in 0..5 {
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn is_clipboard_empty_or_text() -> bool {
    if !open_clipboard_retry() {
        return false;
    }
    let res = unsafe {
        let count = CountClipboardFormats();
        if count == 0 {
            true
        } else if IsClipboardFormatAvailable(CF_HDROP) != 0
            || IsClipboardFormatAvailable(CF_BITMAP) != 0
            || IsClipboardFormatAvailable(CF_DIB) != 0
        {
            false
        } else {
            IsClipboardFormatAvailable(CF_UNICODETEXT) != 0
        }
    };
    unsafe {
        CloseClipboard();
    }
    res
}

fn get_clipboard_text() -> Option<String> {
    if !open_clipboard_retry() {
        return None;
    }
    let result = unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
            None
        } else {
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                None
            } else {
                let ptr = GlobalLock(handle) as *const u16;
                if ptr.is_null() {
                    None
                } else {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let s = String::from_utf16_lossy(slice);
                    GlobalUnlock(handle);
                    Some(s)
                }
            }
        }
    };
    unsafe {
        CloseClipboard();
    }
    result
}

fn set_clipboard_text(text: &str) -> bool {
    if !open_clipboard_retry() {
        return false;
    }
    let wide = to_wide(text);
    let bytes = wide.len() * 2;
    let ok = unsafe {
        EmptyClipboard();
        let h_mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if h_mem.is_null() {
            false
        } else {
            let ptr = GlobalLock(h_mem) as *mut u16;
            if ptr.is_null() {
                false
            } else {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(h_mem);
                !SetClipboardData(CF_UNICODETEXT, h_mem).is_null()
            }
        }
    };
    unsafe {
        CloseClipboard();
    }
    ok
}

fn clear_clipboard() {
    if open_clipboard_retry() {
        unsafe {
            EmptyClipboard();
            CloseClipboard();
        }
    }
}

fn key_input(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send_key_combo(vks: &[u16]) {
    let mut seq = Vec::with_capacity(vks.len() * 2);
    for &vk in vks {
        seq.push(key_input(vk, false));
    }
    for &vk in vks.iter().rev() {
        seq.push(key_input(vk, true));
    }
    unsafe {
        SendInput(
            seq.len() as u32,
            seq.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

fn send_unicode_text(text: &str, char_delay_ms: u64) {
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.is_empty() {
        return;
    }
    if char_delay_ms == 0 {
        let mut seq = Vec::with_capacity(units.len() * 2);
        for code in units {
            seq.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: code,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            seq.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: code,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
        unsafe {
            SendInput(
                seq.len() as u32,
                seq.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
        return;
    }

    // Pace keystrokes above Codex TUI's `paste_burst` threshold so `$` opens SkillPopup.
    let total = units.len();
    for (idx, code) in units.into_iter().enumerate() {
        let pair = [
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: code,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: code,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            },
        ];
        unsafe {
            SendInput(
                pair.len() as u32,
                pair.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
        if idx + 1 < total {
            std::thread::sleep(Duration::from_millis(char_delay_ms));
        }
    }
}

/// Split a Codex command (`$skill-name [flags...]`) into `("$skill-name", "flags...")`.
/// Returns `None` for `/slash` commands or flags-only strings so they use normal 1-shot paste.
pub fn split_codex_command(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'$' || !bytes[1].is_ascii_lowercase() {
        return None;
    }
    let mut end = 1usize;
    while end < bytes.len()
        && (bytes[end].is_ascii_lowercase()
            || bytes[end].is_ascii_digit()
            || bytes[end] == b'-'
            || bytes[end] == b'_')
    {
        end += 1;
    }
    if end < 3 {
        return None;
    }
    let rest = text[end..].trim_start();
    Some((&text[..end], rest))
}

/// Extract last `/skill-name` or `$skill-name` from a line of text along with its prefix.
pub fn extract_skill_mention_with_prefix(line: &str) -> Option<(char, String)> {
    let bytes = line.as_bytes();
    let mut last: Option<(char, String)> = None;
    let mut i = 0usize;
    while i + 2 < bytes.len() {
        if bytes[i] == b'/' || bytes[i] == b'$' {
            let prev_ok = i == 0 || bytes[i - 1].is_ascii_whitespace();
            if prev_ok {
                let prefix = bytes[i] as char;
                let start = i + 1;
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_lowercase()
                        || bytes[end].is_ascii_digit()
                        || bytes[end] == b'-'
                        || bytes[end] == b'_')
                {
                    end += 1;
                }
                let token = &line[start..end];
                if token.len() >= 2 && token.as_bytes()[0].is_ascii_lowercase() {
                    last = Some((prefix, token.to_string()));
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    last
}

/// Extract last `/skill-name` or `$skill-name` from a line of text.
#[allow(dead_code)]
pub fn extract_skill_mention(line: &str) -> Option<String> {
    extract_skill_mention_with_prefix(line).map(|(_, name)| name)
}

pub fn peek_current_line_skill() -> Option<(char, String)> {
    if !is_clipboard_empty_or_text() {
        return None;
    }
    let saved = get_clipboard_text();
    let sentinel = "__AGENT_SKILL_PALETTE_EMPTY__";
    set_clipboard_text(sentinel);

    send_key_combo(&[VK_SHIFT, VK_HOME]);
    std::thread::sleep(Duration::from_millis(20));
    send_key_combo(&[VK_CONTROL, VK_C]);
    std::thread::sleep(Duration::from_millis(30));
    send_key_combo(&[VK_RIGHT]);

    let copied = get_clipboard_text().unwrap_or_default();

    if let Some(prev) = saved {
        set_clipboard_text(&prev);
    } else {
        clear_clipboard();
    }

    if copied.is_empty() || copied == sentinel {
        return None;
    }
    extract_skill_mention_with_prefix(&copied)
}

pub fn wait_for_enter_release() {
    let deadline = std::time::Instant::now() + Duration::from_millis(400);
    while std::time::Instant::now() < deadline {
        let down = unsafe { GetAsyncKeyState(VK_RETURN as i32) as u16 } & 0x8000 != 0;
        if !down {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(25));
}

/// Temporarily attach the current UI thread to the foreground window's thread
/// so `window.activate_window()` can reliably claim keyboard focus on Windows.
pub fn with_foreground_thread_attached(f: impl FnOnce()) {
    let fg = unsafe { GetForegroundWindow() };
    let mut fg_tid = 0u32;
    if !fg.is_null() {
        unsafe {
            GetWindowThreadProcessId(fg, &mut fg_tid);
        }
    }
    let cur_tid = unsafe { GetCurrentThreadId() };
    let attached = fg_tid != 0 && fg_tid != cur_tid && unsafe { AttachThreadInput(fg_tid, cur_tid, 1) } != 0;
    f();
    if attached {
        unsafe {
            AttachThreadInput(fg_tid, cur_tid, 0);
        }
    }
}

pub fn paste_text_to_window(
    hwnd: isize,
    text: &str,
    delay_ms: u64,
    codex_auto_tab: bool,
    codex_char_delay_ms: u64,
    codex_tab_delay_ms: u64,
) {
    if text.is_empty() {
        return;
    }

    if hwnd != 0 {
        unsafe {
            SetForegroundWindow(hwnd as HWND);
        }
    }
    std::thread::sleep(Duration::from_millis(delay_ms.max(10)));

    if codex_auto_tab && let Some((skill_token, rest_flags)) = split_codex_command(text) {
        // Optional 2-phase Codex auto-Tab mode (disabled by default to avoid Tab-submit conflicts).
        send_unicode_text(skill_token, codex_char_delay_ms);
        std::thread::sleep(Duration::from_millis(codex_tab_delay_ms.max(20)));
        send_key_combo(&[VK_TAB]);
        if rest_flags.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(40));
        paste_via_clipboard(rest_flags);
        return;
    }

    paste_via_clipboard(text);
}

fn paste_via_clipboard(text: &str) {
    let can_restore = is_clipboard_empty_or_text();
    let saved = if can_restore {
        get_clipboard_text()
    } else {
        None
    };

    set_clipboard_text(text);
    std::thread::sleep(Duration::from_millis(20));
    send_key_combo(&[VK_CONTROL, VK_V]);
    std::thread::sleep(Duration::from_millis(50));

    if can_restore {
        if let Some(prev) = saved {
            set_clipboard_text(&prev);
        } else {
            clear_clipboard();
        }
    }
}

struct ThreadState {
    tx: smol::channel::Sender<Win32Event>,
    target_processes: Vec<String>,
    auto_peek: bool,
    config_path: std::path::PathBuf,
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
            hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
        ) as *mut ThreadState
    };

    match msg {
        WM_HOTKEY if wparam == HOTKEY_ID as usize => {
            if !ptr.is_null() {
                let state = unsafe { &*ptr };
                let (fg_hwnd, exe) = get_foreground_window_and_process();
                let matches = state
                    .target_processes
                    .iter()
                    .any(|p| p.eq_ignore_ascii_case(&exe));
                if matches {
                    let (peek_prefix, detected_skill) = if state.auto_peek {
                        match peek_current_line_skill() {
                            Some((p, s)) => (Some(p), Some(s)),
                            None => (None, None),
                        }
                    } else {
                        (None, None)
                    };
                    let detected_prefix = peek_prefix
                        .or_else(|| infer_prefix_from_window(&exe, &get_window_title(fg_hwnd)));
                    let anchor = compute_anchor(fg_hwnd);
                    let _ = state.tx.send_blocking(Win32Event::OpenPicker {
                        target_hwnd: fg_hwnd,
                        detected_prefix,
                        detected_skill,
                        anchor,
                    });
                }
            }
            0
        }
        WM_TRAYICON => {
            if lparam as u32 == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            0
        }
        WM_COMMAND => {
            if !ptr.is_null() {
                let state = unsafe { &*ptr };
                let cmd = wparam & 0xFFFF;
                match cmd {
                    CMD_OPEN_PICKER => {
                        let _ = state.tx.send_blocking(Win32Event::OpenManualPicker);
                    }
                    CMD_TOGGLE_STARTUP => {
                        let currently = is_startup_enabled();
                        set_startup_enabled(!currently);
                    }
                    CMD_RELOAD_SKILLS => {
                        let _ = state.tx.send_blocking(Win32Event::ReloadIndex);
                    }
                    CMD_OPEN_CONFIG => {
                        open_file_in_shell(&state.config_path);
                    }
                    CMD_EXIT => {
                        let _ = state.tx.send_blocking(Win32Event::Quit);
                        unsafe {
                            PostQuitMessage(0);
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn show_tray_menu(hwnd: HWND) {
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return;
        }
        let open_lbl = to_wide("Mở Skill Palette (Alt+M)");
        let startup_lbl = to_wide("Khởi động cùng Windows");
        let reload_lbl = to_wide("Tải lại danh sách Skill (F5)");
        let cfg_lbl = to_wide("Mở config.json");
        let exit_lbl = to_wide("Thoát");

        let startup_flags = if is_startup_enabled() {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };

        AppendMenuW(hmenu, MF_STRING, CMD_OPEN_PICKER, open_lbl.as_ptr());
        AppendMenuW(hmenu, startup_flags, CMD_TOGGLE_STARTUP, startup_lbl.as_ptr());
        AppendMenuW(hmenu, MF_STRING, CMD_RELOAD_SKILLS, reload_lbl.as_ptr());
        AppendMenuW(hmenu, MF_STRING, CMD_OPEN_CONFIG, cfg_lbl.as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        AppendMenuW(hmenu, MF_STRING, CMD_EXIT, exit_lbl.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(hmenu);
    }
}

pub fn start_win32_thread(
    hotkey: String,
    target_processes: Vec<String>,
    auto_peek: bool,
    config_path: std::path::PathBuf,
    tx: smol::channel::Sender<Win32Event>,
) {
    std::thread::spawn(move || {
        let hinstance: HMODULE = unsafe { GetModuleHandleW(null()) };
        let class_name = to_wide("AgentSkillPaletteTrayClass");
        let app_icon = load_app_icon(hinstance);
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: app_icon,
            hCursor: null_mut(),
            hbrBackground: null_mut() as HBRUSH,
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };

        unsafe {
            RegisterClassW(&wc);
        }

        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            )
        };
        if hwnd.is_null() {
            return;
        }
        TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);

        let state = Box::new(ThreadState {
            tx,
            target_processes,
            auto_peek,
            config_path,
        });
        let state_ptr = Box::into_raw(state);
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                state_ptr as isize,
            );
        }

        let (mods, vk) = parse_hotkey(&hotkey);
        unsafe {
            RegisterHotKey(hwnd, HOTKEY_ID, mods, vk);
        }

        // Add System Tray icon
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = app_icon;
        let tip = to_wide(APP_TRAY_TOOLTIP);
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
        unsafe {
            Shell_NotifyIconW(NIM_ADD, &nid);
        }

        let mut msg: MSG = unsafe { std::mem::zeroed() };
        unsafe {
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            Shell_NotifyIconW(NIM_DELETE, &nid);
            UnregisterHotKey(hwnd, HOTKEY_ID);
            drop(Box::from_raw(state_ptr));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_skill_mention_supports_slash_and_dollar() {
        assert_eq!(
            extract_skill_mention_with_prefix("/plan "),
            Some(('/', "plan".to_string()))
        );
        assert_eq!(
            extract_skill_mention_with_prefix("run $code-review --fast"),
            Some(('$', "code-review".to_string()))
        );
        assert_eq!(
            extract_skill_mention("/commit "),
            Some("commit".to_string())
        );
        assert_eq!(extract_skill_mention_with_prefix("plain text"), None);
    }

    #[test]
    fn app_icon_ico_has_valid_header_and_multi_sizes() {
        let bytes = include_bytes!("../assets/app-icon.ico");
        assert!(bytes.len() > 6, "app-icon.ico must not be empty");
        assert_eq!(&bytes[0..4], &[0x00, 0x00, 0x01, 0x00]);
        let count = u16::from_le_bytes([bytes[4], bytes[5]]);
        assert!(count >= 4, "expected >= 4 icon sizes, got {count}");
    }

    #[test]
    fn tray_tooltip_contains_app_name_and_author() {
        assert!(APP_TRAY_TOOLTIP.contains("Agent Skill Palette"));
        assert!(APP_TRAY_TOOLTIP.contains("Lê Long"));
        let wide_len = to_wide(APP_TRAY_TOOLTIP).len();
        assert!(wide_len <= 128, "szTip UTF-16 length {wide_len} exceeds 128");
    }

    #[test]
    fn split_codex_command_separates_skill_and_flags() {
        assert_eq!(
            split_codex_command("$plan --hard --tdd "),
            Some(("$plan", "--hard --tdd "))
        );
        assert_eq!(split_codex_command("$commit "), Some(("$commit", "")));
        assert_eq!(split_codex_command("/plan --hard "), None);
        assert_eq!(split_codex_command("--hard --tdd "), None);
    }

    #[test]
    fn infer_prefix_from_window_detects_codex_and_slash_agents() {
        assert_eq!(
            infer_prefix_from_window("WindowsTerminal.exe", "codex — D:\\repo"),
            Some('$')
        );
        assert_eq!(
            infer_prefix_from_window("Orca.exe", "Orca IDE"),
            None
        );
        assert_eq!(
            infer_prefix_from_window("WindowsTerminal.exe", "Claude Code"),
            Some('/')
        );
        assert_eq!(
            infer_prefix_from_window("WindowsTerminal.exe", "PowerShell"),
            None
        );
    }
}
