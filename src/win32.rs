//! Win32 integration: single-instance mutex, RegisterHotKey, System Tray,
//! HKCU Startup toggle, Orca.exe foreground detection, and safe clipboard peek/paste.

use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, GlobalFree, HANDLE, HMODULE, HWND, LPARAM,
    LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HBRUSH, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    MonitorFromWindow,
};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, CountClipboardFormats, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, CreateMutexW, GetCurrentThreadId, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    RegisterHotKey, SendInput, UnregisterHotKey, VK_C, VK_CONTROL, VK_HOME, VK_LEFT, VK_LWIN,
    VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_TAB, VK_V,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, AppendMenuW, BringWindowToTop, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW,
    GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
    GetWindowTextW, GetWindowThreadProcessId, HICON, HWND_TOPMOST, IDI_APPLICATION,
    IsHungAppWindow, IsWindow, LoadIconW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_HOTKEY, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};

const CF_TEXT: u32 = 1;
const CF_OEMTEXT: u32 = 7;
const CF_UNICODETEXT: u32 = 13;
const CF_LOCALE: u32 = 16;

const WM_TRAYICON: u32 = WM_APP + 1;
const WM_RELOAD_WIN32_CFG: u32 = WM_APP + 2;
const WM_WAKEUP_PALETTE: u32 = WM_APP + 3;
const HOTKEY_ID: i32 = 1;
const TRAY_CLASS_NAME: &str = "AgentSkillPaletteTrayClass";

const CMD_OPEN_PICKER: usize = 1001;
const CMD_TOGGLE_STARTUP: usize = 1002;
const CMD_RELOAD_SKILLS: usize = 1003;
const CMD_OPEN_CONFIG: usize = 1004;
const CMD_EXIT: usize = 1005;

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "AgentSkillPalette";

#[cfg_attr(not(test), allow(dead_code))]
pub const APP_TRAY_TOOLTIP: &str = "Agent Skill Palette (Alt+M) · by Lê Long";

pub fn format_tray_tooltip(hotkey: &str, hk_ok: bool) -> String {
    if hk_ok {
        format!("Agent Skill Palette ({hotkey}) · by Lê Long")
    } else {
        format!("Agent Skill Palette ({hotkey} TRÙNG PHÍM!) · by Lê Long")
    }
}

fn write_wide_bounded(dst: &mut [u16], text: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let max_units = dst.len() - 1;
    for (i, unit) in text.encode_utf16().take(max_units).enumerate() {
        dst[i] = unit;
    }
}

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

/// Configure native Windows 11 8px rounded corners and disable DWM fade/scale transitions
/// directly on the palette `HWND` once at creation.
pub fn configure_popup_dwm(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd as HWND;
    let round: u32 = DWMWCP_ROUND as u32;
    let disable_transitions: u32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            &disable_transitions as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[allow(dead_code)]
pub fn set_window_cloaked(hwnd: isize, cloaked: bool) {
    if hwnd == 0 {
        return;
    }
    let val: u32 = if cloaked { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_CLOAK as u32,
            &val as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

pub fn compute_outer_rect_for_client(
    work: RECT,
    client_w: i32,
    client_h: i32,
    dpi: u32,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
) -> RECT {
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut frame, style, 0, ex_style, dpi.max(96));
    }
    // Matches `gpui-fast-windows` `WindowBorderOffset::new(..., hide_title_bar = true)` (`top = 0`).
    let left_off = -frame.left;
    let right_off = frame.right;
    let bottom_off = frame.bottom;
    let outer_w = client_w + left_off + right_off;
    let outer_h = client_h + bottom_off;
    let work_w = (work.right - work.left).max(1);
    let work_h = (work.bottom - work.top).max(1);
    let x = work.left + ((work_w - outer_w) / 2).max(0);
    let y = work.top + ((work_h - outer_h) / 2).max(0);
    RECT {
        left: x,
        top: y,
        right: x + outer_w,
        bottom: y + outer_h,
    }
}

/// Center the hidden palette window cleanly inside `target_hwnd`'s monitor work area,
/// handling mixed-DPI transitions in 2 steps while still `SW_HIDE`. Returns `(target_dpi, same_dpi)`.
pub fn position_centered_hidden(
    hwnd: isize,
    target_hwnd: isize,
    logical_w: f32,
    logical_h: f32,
) -> (u32, bool) {
    if hwnd == 0 {
        return (96, true);
    }
    let h = hwnd as HWND;
    let hmon = if target_hwnd != 0 {
        unsafe { MonitorFromWindow(target_hwnd as HWND, MONITOR_DEFAULTTONEAREST) }
    } else {
        let mut pt = POINT { x: 0, y: 0 };
        unsafe {
            let _ = GetCursorPos(&mut pt);
            MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
        }
    };
    if hmon.is_null() {
        return (96, true);
    }
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if unsafe { GetMonitorInfoW(hmon, &mut mi) } == 0 {
        return (96, true);
    }

    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) } != 0
        || dpi_x == 0
    {
        dpi_x = 96;
    }
    let cur_dpi = unsafe { GetDpiForWindow(h) };
    let cur_dpi = if cur_dpi == 0 { dpi_x } else { cur_dpi };

    let scale = (dpi_x as f32) / 96.0;
    let client_w = (logical_w * scale).round() as i32;
    let client_h = (logical_h * scale).round() as i32;
    let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as WINDOW_STYLE;
    let ex_style = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as WINDOW_EX_STYLE;
    let rect = compute_outer_rect_for_client(mi.rcWork, client_w, client_h, dpi_x, style, ex_style);
    let outer_w = rect.right - rect.left;
    let outer_h = rect.bottom - rect.top;
    let same_dpi = cur_dpi == dpi_x;

    unsafe {
        if same_dpi {
            let _ = SetWindowPos(
                h,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE,
            );
        } else {
            // Step 1 places the full window inside the target monitor (>50% area triggers `WM_DPICHANGED`).
            let _ = SetWindowPos(
                h,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                outer_w,
                outer_h,
                SWP_NOACTIVATE,
            );
            // Step 2 re-applies exact centered rect in case `handle_dpi_changed_msg` used Windows' suggested rect.
            let _ = SetWindowPos(
                h,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                outer_w,
                outer_h,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    (dpi_x, same_dpi)
}

/// Synchronously reveal `hwnd` and claim keyboard focus, guarding `AttachThreadInput` against hung foreground windows.
/// Returns whether `hwnd` actually became the foreground window (false implies UIPI/elevated block).
pub fn show_and_focus_sync(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let h = hwnd as HWND;
    unsafe {
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
        if GetForegroundWindow() != h {
            let fg = GetForegroundWindow();
            let mut fg_tid = 0u32;
            if !fg.is_null() && IsHungAppWindow(fg) == 0 {
                GetWindowThreadProcessId(fg, &mut fg_tid);
            }
            let cur_tid = GetCurrentThreadId();
            let attached =
                fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(fg_tid, cur_tid, 1) != 0;
            let _ = SetForegroundWindow(h);
            let _ = BringWindowToTop(h);
            if attached {
                AttachThreadInput(fg_tid, cur_tid, 0);
            }
        }
        GetForegroundWindow() == h
    }
}

pub fn are_confirm_keys_down() -> bool {
    unsafe {
        let enter_down = (GetAsyncKeyState(VK_RETURN as i32) as u16) & 0x8000 != 0;
        let ctrl_down = (GetAsyncKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0;
        let alt_down = (GetAsyncKeyState(VK_MENU as i32) as u16) & 0x8000 != 0;
        let shift_down = (GetAsyncKeyState(VK_SHIFT as i32) as u16) & 0x8000 != 0;
        enter_down || ctrl_down || alt_down || shift_down
    }
}

pub fn is_builtin_terminal_host(exe: &str) -> bool {
    let trimmed = exe.trim();
    trimmed.eq_ignore_ascii_case("WindowsTerminal.exe")
        || trimmed.eq_ignore_ascii_case("conhost.exe")
        || trimmed.eq_ignore_ascii_case("cmd.exe")
        || trimmed.eq_ignore_ascii_case("powershell.exe")
        || trimmed.eq_ignore_ascii_case("pwsh.exe")
        || trimmed.eq_ignore_ascii_case("alacritty.exe")
        || trimmed.eq_ignore_ascii_case("wezterm-gui.exe")
        || trimmed.eq_ignore_ascii_case("mintty.exe")
}

pub fn should_auto_peek(
    auto_peek: bool,
    exe: &str,
    exclude_processes: &[String],
    busy: bool,
) -> bool {
    if !auto_peek || busy || is_builtin_terminal_host(exe) {
        return false;
    }
    !exclude_processes
        .iter()
        .any(|p| p.trim().eq_ignore_ascii_case(exe.trim()))
}

pub fn compute_codex_auto_tab_paste(rest_flags: &str, cursor_left_steps: usize) -> (String, usize) {
    if cursor_left_steps > 0 && !rest_flags.is_empty() {
        (format!(" {rest_flags}"), rest_flags.chars().count() + 1)
    } else {
        (rest_flags.to_string(), cursor_left_steps)
    }
}

/// Restore foreground to `target_hwnd` only when `force_restore_target` is set or the popup
/// still holds focus, then hide via `SW_HIDE`.
pub fn hide_popup_and_restore_target(
    popup_hwnd: isize,
    target_hwnd: isize,
    force_restore_target: bool,
) {
    if target_hwnd != 0
        && (force_restore_target
            || (popup_hwnd != 0 && unsafe { GetForegroundWindow() == popup_hwnd as HWND }))
    {
        unsafe {
            let _ = SetForegroundWindow(target_hwnd as HWND);
        }
    }
    if popup_hwnd != 0 {
        unsafe {
            let _ = ShowWindow(popup_hwnd as HWND, SW_HIDE);
        }
    }
}

#[derive(Debug, Clone)]
pub enum Win32Event {
    OpenPicker {
        target_hwnd: isize,
        detected_prefix: Option<char>,
        detected_skill: Option<String>,
        window_title: String,
        t0: std::time::Instant,
        t1_send_us: u64,
    },
    OpenManualPicker {
        t0: std::time::Instant,
        t1_send_us: u64,
    },
    ReloadIndex,
    Quit,
}

pub fn notify_win32_reload() {
    let raw = TRAY_HWND.load(Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            PostMessageW(raw as HWND, WM_RELOAD_WIN32_CFG, 0, 0);
        }
    }
}

pub fn wakeup_existing_instance() {
    let cls = to_wide(TRAY_CLASS_NAME);
    let hwnd = unsafe { FindWindowW(cls.as_ptr(), null()) };
    if !hwnd.is_null() {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(hwnd, WM_WAKEUP_PALETTE, 0, 0);
        }
    }
}

fn is_safe_local_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    if s.is_empty() || s.starts_with("\\\\") || s.starts_with("//") {
        return false;
    }
    path.exists()
}

pub fn reveal_in_explorer(path: &Path) {
    if !is_safe_local_path(path) {
        return;
    }
    let owned = path.to_path_buf();
    std::thread::spawn(move || {
        let canonical = std::fs::canonicalize(&owned).unwrap_or(owned);
        let path_str = canonical.to_string_lossy();
        if path_str.starts_with("\\\\?\\UNC\\") || path_str.contains('"') {
            return;
        }
        let clean = path_str.strip_prefix("\\\\?\\").unwrap_or(&path_str);
        if clean.starts_with("\\\\") || clean.starts_with("//") || clean.is_empty() {
            return;
        }
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let explorer = PathBuf::from(sys_root).join("explorer.exe");
        let op = to_wide("open");
        let exe = to_wide(&explorer.to_string_lossy());
        let args = to_wide(&format!("/select,\"{clean}\""));
        unsafe {
            ShellExecuteW(null_mut(), op.as_ptr(), exe.as_ptr(), args.as_ptr(), null(), SW_SHOW);
        }
    });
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
    if !is_safe_local_path(path) {
        return;
    }
    let owned = path.to_path_buf();
    std::thread::spawn(move || {
        let verb = to_wide("open");
        let file = to_wide(&owned.to_string_lossy());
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
    });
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

fn open_clipboard_retry() -> bool {
    for _ in 0..5 {
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

fn open_clipboard_guard() -> Option<ClipboardGuard> {
    if open_clipboard_retry() {
        Some(ClipboardGuard)
    } else {
        None
    }
}

pub fn is_plain_text_clipboard_format(fmt: u32) -> bool {
    matches!(fmt, CF_UNICODETEXT | CF_TEXT | CF_OEMTEXT | CF_LOCALE)
}

enum ClipboardSnapshot {
    Empty,
    PlainText(String),
    NonPlainOrBusy,
}

fn read_locked_unicode_clipboard() -> Option<String> {
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            return None;
        }
        let max_units = GlobalSize(handle) / std::mem::size_of::<u16>();
        if max_units == 0 {
            return None;
        }
        let ptr = GlobalLock(handle) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        while len < max_units && *ptr.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        GlobalUnlock(handle);
        Some(s)
    }
}

fn snapshot_plain_text_clipboard() -> ClipboardSnapshot {
    let Some(_guard) = open_clipboard_guard() else {
        return ClipboardSnapshot::NonPlainOrBusy;
    };
    unsafe {
        if CountClipboardFormats() == 0 {
            return ClipboardSnapshot::Empty;
        }
        let mut fmt = EnumClipboardFormats(0);
        while fmt != 0 {
            if !is_plain_text_clipboard_format(fmt) {
                return ClipboardSnapshot::NonPlainOrBusy;
            }
            fmt = EnumClipboardFormats(fmt);
        }
        if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
            return ClipboardSnapshot::NonPlainOrBusy;
        }
    }
    read_locked_unicode_clipboard()
        .map(ClipboardSnapshot::PlainText)
        .unwrap_or(ClipboardSnapshot::NonPlainOrBusy)
}

fn read_unicode_clipboard_only() -> Option<String> {
    let _guard = open_clipboard_guard()?;
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
            return None;
        }
    }
    read_locked_unicode_clipboard()
}

fn is_user_home_dir(dir: &Path, user_home: Option<&Path>) -> bool {
    let Some(home) = user_home else {
        return false;
    };
    let a = dir.to_string_lossy().trim_end_matches(['\\', '/']).to_ascii_lowercase();
    let b = home.to_string_lossy().trim_end_matches(['\\', '/']).to_ascii_lowercase();
    !a.is_empty() && a == b
}

fn find_repo_root_with_home(start: &Path, user_home: Option<&Path>) -> Option<PathBuf> {
    let mut cur = Some(start);
    for _ in 0..5 {
        let dir = cur?;
        if is_user_home_dir(dir, user_home) {
            return None;
        }
        if dir.join(".git").exists()
            || dir.join(".claude").is_dir()
            || dir.join(".agents").is_dir()
            || dir.join(".codex").is_dir()
        {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

fn is_windows_drive_path(tok: &str) -> bool {
    let b = tok.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

/// Safely resolve active workspace/project root from window title + configured `workspace_roots`.
/// Never reads remote process memory or PEB, and never mistakes `%USERPROFILE%` for a project root.
pub fn resolve_project_dir_from_title_with_home(
    title: &str,
    workspace_roots: &[String],
    user_home: Option<&Path>,
) -> Option<PathBuf> {
    if title.trim().is_empty() {
        return None;
    }
    for segment in title.split(['—', '|', '•']) {
        let seg = segment.trim();
        for tok in seg.split(" - ").map(str::trim) {
            if is_windows_drive_path(tok) {
                let candidate = Path::new(tok);
                if candidate.is_dir()
                    && let Some(root) = find_repo_root_with_home(candidate, user_home)
                {
                    return Some(root);
                }
            }
            if !tok.is_empty()
                && tok != "."
                && tok != ".."
                && !tok.contains('\\')
                && !tok.contains('/')
                && !tok.contains(':')
            {
                for base in workspace_roots {
                    let joined = Path::new(base.trim()).join(tok);
                    if joined.is_dir()
                        && let Some(root) = find_repo_root_with_home(&joined, user_home)
                    {
                        return Some(root);
                    }
                }
            }
        }
    }
    None
}

pub fn resolve_project_dir_from_title(
    title: &str,
    workspace_roots: &[String],
) -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    resolve_project_dir_from_title_with_home(title, workspace_roots, home.as_deref())
}

pub fn copy_to_clipboard(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    set_clipboard_text(text)
}

fn set_clipboard_text(text: &str) -> bool {
    let Some(_guard) = open_clipboard_guard() else {
        return false;
    };
    let wide = to_wide(text);
    let bytes = wide.len() * 2;
    unsafe {
        EmptyClipboard();
        let h_mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if h_mem.is_null() {
            false
        } else {
            let ptr = GlobalLock(h_mem) as *mut u16;
            if ptr.is_null() {
                GlobalFree(h_mem);
                false
            } else {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(h_mem);
                if SetClipboardData(CF_UNICODETEXT, h_mem).is_null() {
                    GlobalFree(h_mem);
                    false
                } else {
                    true
                }
            }
        }
    }
}

fn clear_clipboard() {
    if let Some(_guard) = open_clipboard_guard() {
        unsafe {
            EmptyClipboard();
        }
    }
}

fn key_input(vk: u16, up: bool) -> INPUT {
    let ext = if matches!(vk, VK_HOME | VK_LEFT | VK_RIGHT) {
        KEYEVENTF_EXTENDEDKEY
    } else {
        0
    };
    let flags = ext | if up { KEYEVENTF_KEYUP } else { 0 };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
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

fn any_modifier_down() -> bool {
    unsafe {
        let alt_down = (GetAsyncKeyState(VK_MENU as i32) as u16) & 0x8000 != 0;
        let ctrl_down = (GetAsyncKeyState(VK_CONTROL as i32) as u16) & 0x8000 != 0;
        let shift_down = (GetAsyncKeyState(VK_SHIFT as i32) as u16) & 0x8000 != 0;
        let lwin_down = (GetAsyncKeyState(VK_LWIN as i32) as u16) & 0x8000 != 0;
        let rwin_down = (GetAsyncKeyState(VK_RWIN as i32) as u16) & 0x8000 != 0;
        alt_down || ctrl_down || shift_down || lwin_down || rwin_down
    }
}

fn wait_for_modifiers_released(timeout_ms: u64) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if !any_modifier_down() {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

fn restore_clipboard_if_unchanged(saved: Option<&str>, expected_seq: u32, copied_other: bool) {
    let cur_seq = unsafe { GetClipboardSequenceNumber() };
    if !copied_other && cur_seq != expected_seq {
        return;
    }
    if let Some(prev) = saved {
        if !set_clipboard_text(prev) {
            std::thread::sleep(Duration::from_millis(15));
            let _ = set_clipboard_text(prev);
        }
    } else {
        clear_clipboard();
    }
}

pub fn peek_current_line_skill(fg_hwnd: isize) -> Option<(char, String)> {
    if !wait_for_modifiers_released(150) {
        return None;
    }
    if fg_hwnd != 0 && unsafe { GetForegroundWindow() != fg_hwnd as HWND } {
        return None;
    }

    let saved = match snapshot_plain_text_clipboard() {
        ClipboardSnapshot::NonPlainOrBusy => return None,
        ClipboardSnapshot::Empty => None,
        ClipboardSnapshot::PlainText(prev) => Some(prev),
    };
    let sentinel = "__AGENT_SKILL_PALETTE_EMPTY__";
    if !set_clipboard_text(sentinel) {
        return None;
    }
    let seq_after_sentinel = unsafe { GetClipboardSequenceNumber() };

    if fg_hwnd != 0 && unsafe { GetForegroundWindow() != fg_hwnd as HWND } {
        restore_clipboard_if_unchanged(saved.as_deref(), seq_after_sentinel, false);
        return None;
    }
    send_key_combo(&[VK_SHIFT, VK_HOME]);
    std::thread::sleep(Duration::from_millis(20));
    if fg_hwnd != 0 && unsafe { GetForegroundWindow() != fg_hwnd as HWND } {
        restore_clipboard_if_unchanged(saved.as_deref(), seq_after_sentinel, false);
        return None;
    }
    send_key_combo(&[VK_CONTROL, VK_C]);
    std::thread::sleep(Duration::from_millis(30));

    let copied = read_unicode_clipboard_only().unwrap_or_default();
    let copied_new = !copied.is_empty() && copied != sentinel;
    if copied_new && (fg_hwnd == 0 || unsafe { GetForegroundWindow() == fg_hwnd as HWND }) {
        send_key_combo(&[VK_RIGHT]);
    }

    if copied == sentinel || unsafe { GetClipboardSequenceNumber() } == seq_after_sentinel || copied_new
    {
        restore_clipboard_if_unchanged(saved.as_deref(), seq_after_sentinel, copied_new);
    }

    if !copied_new {
        return None;
    }
    extract_skill_mention_with_prefix(&copied)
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

fn send_left_arrow_batch(steps: usize) {
    if steps == 0 {
        return;
    }
    let mut seq = Vec::with_capacity(steps * 2);
    for _ in 0..steps {
        seq.push(key_input(VK_LEFT, false));
        seq.push(key_input(VK_LEFT, true));
    }
    unsafe {
        SendInput(
            seq.len() as u32,
            seq.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

fn is_target_still_foreground(hwnd: isize) -> bool {
    hwnd == 0
        || unsafe { IsWindow(hwnd as HWND) != 0 && GetForegroundWindow() == hwnd as HWND }
}

pub fn paste_text_to_window(
    hwnd: isize,
    text: &str,
    cursor_left_steps: usize,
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

    if !is_target_still_foreground(hwnd) {
        let _ = copy_to_clipboard(text);
        return;
    }

    let mut effective_left_steps = cursor_left_steps;
    if codex_auto_tab && let Some((skill_token, rest_flags)) = split_codex_command(text) {
        // Optional 2-phase Codex auto-Tab mode (disabled by default to avoid Tab-submit conflicts).
        send_unicode_text(skill_token, codex_char_delay_ms);
        std::thread::sleep(Duration::from_millis(codex_tab_delay_ms.max(20)));
        if !is_target_still_foreground(hwnd) {
            return;
        }
        send_key_combo(&[VK_TAB]);
        if !rest_flags.is_empty() {
            let (paste_flags, adjusted_left) =
                compute_codex_auto_tab_paste(rest_flags, cursor_left_steps);
            effective_left_steps = adjusted_left;
            std::thread::sleep(Duration::from_millis(40));
            if !is_target_still_foreground(hwnd) {
                return;
            }
            paste_via_clipboard(&paste_flags);
        }
    } else {
        paste_via_clipboard(text);
    }

    if effective_left_steps > 0 && is_target_still_foreground(hwnd) {
        std::thread::sleep(Duration::from_millis(delay_ms.max(25)));
        if is_target_still_foreground(hwnd) {
            send_left_arrow_batch(effective_left_steps);
        }
    }
}

fn paste_via_clipboard(text: &str) {
    let saved = match snapshot_plain_text_clipboard() {
        ClipboardSnapshot::NonPlainOrBusy => {
            // Preserve non-text, rich, or contended clipboards by typing Unicode directly.
            send_unicode_text(text, 0);
            return;
        }
        ClipboardSnapshot::Empty => None,
        ClipboardSnapshot::PlainText(prev) => Some(prev),
    };

    if !set_clipboard_text(text) {
        send_unicode_text(text, 0);
        return;
    }
    let seq = unsafe { GetClipboardSequenceNumber() };
    std::thread::sleep(Duration::from_millis(20));
    send_key_combo(&[VK_CONTROL, VK_V]);
    std::thread::sleep(Duration::from_millis(120));

    if unsafe { GetClipboardSequenceNumber() } == seq {
        if let Some(prev) = saved {
            if !set_clipboard_text(&prev) {
                std::thread::sleep(Duration::from_millis(15));
                let _ = set_clipboard_text(&prev);
            }
        } else {
            clear_clipboard();
        }
    }
}

struct ThreadState {
    tx: smol::channel::Sender<Win32Event>,
    hotkey: String,
    hotkey_ok: bool,
    target_processes: Vec<String>,
    peek_exclude_processes: Vec<String>,
    auto_peek: bool,
    popup_open: Arc<AtomicBool>,
    paste_in_flight: Arc<AtomicBool>,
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
                let t0 = std::time::Instant::now();
                let (fg_hwnd, exe, peek_excluded, auto_peek, busy, tx) = {
                    let state = unsafe { &*ptr };
                    let (fg_hwnd, exe) = get_foreground_window_and_process();
                    let matches = state
                        .target_processes
                        .iter()
                        .any(|p| p.eq_ignore_ascii_case(&exe));
                    if !matches {
                        return 0;
                    }
                    let busy = state.popup_open.load(Ordering::Acquire)
                        || state.paste_in_flight.load(Ordering::Acquire);
                    let peek_excluded = !should_auto_peek(
                        state.auto_peek,
                        &exe,
                        &state.peek_exclude_processes,
                        busy,
                    );
                    (
                        fg_hwnd,
                        exe,
                        peek_excluded,
                        state.auto_peek,
                        busy,
                        state.tx.clone(),
                    )
                };
                let (peek_prefix, detected_skill) = if auto_peek && !peek_excluded && !busy {
                    match peek_current_line_skill(fg_hwnd) {
                        Some((p, s)) => (Some(p), Some(s)),
                        None => (None, None),
                    }
                } else {
                    (None, None)
                };
                let window_title = get_window_title(fg_hwnd);
                let detected_prefix =
                    peek_prefix.or_else(|| infer_prefix_from_window(&exe, &window_title));
                unsafe {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                let t1_send_us = t0.elapsed().as_micros().min(u64::MAX as u128) as u64;
                let _ = tx.send_blocking(Win32Event::OpenPicker {
                    target_hwnd: fg_hwnd,
                    detected_prefix,
                    detected_skill,
                    window_title,
                    t0,
                    t1_send_us,
                });
            }
            0
        }
        WM_RELOAD_WIN32_CFG => {
            if !ptr.is_null() {
                let cfg_path = {
                    let state = unsafe { &*ptr };
                    state.config_path.clone()
                };
                let Some(cfg) = crate::config::try_load_config(&cfg_path) else {
                    return 0;
                };
                let maybe_nid: Option<NOTIFYICONDATAW> = {
                    let state = unsafe { &mut *ptr };
                    let needs_hotkey_update = cfg.hotkey != state.hotkey || !state.hotkey_ok;
                    let mut nid_out = None;
                    if needs_hotkey_update {
                        let (old_mods, old_vk) = parse_hotkey(&state.hotkey);
                        let was_ok = state.hotkey_ok;
                        unsafe {
                            UnregisterHotKey(hwnd, HOTKEY_ID);
                        }
                        let (mods, vk) = parse_hotkey(&cfg.hotkey);
                        let hk_ok = unsafe { RegisterHotKey(hwnd, HOTKEY_ID, mods, vk) } != 0;
                        if hk_ok {
                            state.hotkey = cfg.hotkey.clone();
                            state.hotkey_ok = true;
                        } else {
                            // Restore previous working hotkey instead of leaving zero active hotkeys.
                            let restored = was_ok
                                && unsafe { RegisterHotKey(hwnd, HOTKEY_ID, old_mods, old_vk) } != 0;
                            state.hotkey_ok = restored;
                        }
                        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
                        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                        nid.hWnd = hwnd;
                        nid.uID = 1;
                        nid.uFlags = NIF_TIP | if state.hotkey_ok { 0 } else { NIF_INFO };
                        let tip_key = if state.hotkey_ok {
                            &state.hotkey
                        } else {
                            &cfg.hotkey
                        };
                        write_wide_bounded(
                            &mut nid.szTip,
                            &format_tray_tooltip(tip_key, state.hotkey_ok),
                        );
                        if !state.hotkey_ok {
                            nid.dwInfoFlags = NIIF_WARNING;
                            write_wide_bounded(&mut nid.szInfoTitle, "Agent Skill Palette");
                            write_wide_bounded(
                                &mut nid.szInfo,
                                &format!("Phím tắt {} đang bị ứng dụng khác chiếm.", cfg.hotkey),
                            );
                        }
                        nid_out = Some(nid);
                    }
                    state.target_processes = cfg.target_processes;
                    state.peek_exclude_processes = cfg.peek_exclude_processes;
                    state.auto_peek = cfg.auto_peek_line;
                    nid_out
                };
                if let Some(nid) = maybe_nid {
                    unsafe {
                        Shell_NotifyIconW(NIM_MODIFY, &nid);
                    }
                }
            }
            0
        }
        WM_WAKEUP_PALETTE => {
            if !ptr.is_null() {
                let tx = {
                    let state = unsafe { &*ptr };
                    state.tx.clone()
                };
                let t0 = std::time::Instant::now();
                let t1_send_us = t0.elapsed().as_micros().min(u64::MAX as u128) as u64;
                let _ = tx.send_blocking(Win32Event::OpenManualPicker { t0, t1_send_us });
            }
            0
        }
        WM_TRAYICON => {
            if lparam as u32 == WM_RBUTTONUP {
                let hk = if !ptr.is_null() {
                    let state = unsafe { &*ptr };
                    state.hotkey.clone()
                } else {
                    "Alt+M".to_string()
                };
                show_tray_menu(hwnd, &hk);
            }
            0
        }
        WM_COMMAND => {
            if !ptr.is_null() {
                let (tx, config_path) = {
                    let state = unsafe { &*ptr };
                    (state.tx.clone(), state.config_path.clone())
                };
                let cmd = wparam & 0xFFFF;
                match cmd {
                    CMD_OPEN_PICKER => {
                        unsafe {
                            let _ = AllowSetForegroundWindow(ASFW_ANY);
                        }
                        let t0 = std::time::Instant::now();
                        let t1_send_us = t0.elapsed().as_micros().min(u64::MAX as u128) as u64;
                        let _ = tx.send_blocking(Win32Event::OpenManualPicker { t0, t1_send_us });
                    }
                    CMD_TOGGLE_STARTUP => {
                        let currently = is_startup_enabled();
                        set_startup_enabled(!currently);
                    }
                    CMD_RELOAD_SKILLS => {
                        let _ = tx.send_blocking(Win32Event::ReloadIndex);
                    }
                    CMD_OPEN_CONFIG => {
                        open_file_in_shell(&config_path);
                    }
                    CMD_EXIT => {
                        let _ = tx.send_blocking(Win32Event::Quit);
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

fn show_tray_menu(hwnd: HWND, hotkey: &str) {
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return;
        }
        let open_lbl = to_wide(&format!("Mở Skill Palette ({hotkey})"));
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
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(hmenu);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn start_win32_thread(
    hotkey: String,
    target_processes: Vec<String>,
    peek_exclude_processes: Vec<String>,
    auto_peek: bool,
    popup_open: Arc<AtomicBool>,
    paste_in_flight: Arc<AtomicBool>,
    config_path: std::path::PathBuf,
    tx: smol::channel::Sender<Win32Event>,
) {
    std::thread::spawn(move || {
        let hinstance: HMODULE = unsafe { GetModuleHandleW(null()) };
        let class_name = to_wide(TRAY_CLASS_NAME);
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

        let (mods, vk) = parse_hotkey(&hotkey);
        let hk_ok = unsafe { RegisterHotKey(hwnd, HOTKEY_ID, mods, vk) } != 0;

        let state = Box::new(ThreadState {
            tx,
            hotkey: hotkey.clone(),
            hotkey_ok: hk_ok,
            target_processes,
            peek_exclude_processes,
            auto_peek,
            popup_open,
            paste_in_flight,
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

        // Add System Tray icon
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | if hk_ok { 0 } else { NIF_INFO };
        nid.uCallbackMessage = WM_TRAYICON;
        nid.hIcon = app_icon;
        write_wide_bounded(&mut nid.szTip, &format_tray_tooltip(&hotkey, hk_ok));
        if !hk_ok {
            nid.dwInfoFlags = NIIF_WARNING;
            write_wide_bounded(&mut nid.szInfoTitle, "Agent Skill Palette");
            write_wide_bounded(
                &mut nid.szInfo,
                &format!("Phím tắt {hotkey} đang bị ứng dụng khác chiếm."),
            );
        }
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
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                hwnd,
                windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                0,
            );
            TRAY_HWND.store(0, Ordering::SeqCst);
            DestroyWindow(hwnd);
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

    #[test]
    fn format_tray_tooltip_warns_on_hotkey_conflict() {
        let ok = format_tray_tooltip("Alt+Shift+M", true);
        assert!(ok.contains("Alt+Shift+M"));
        assert!(!ok.contains("TRÙNG PHÍM"));

        let bad = format_tray_tooltip("Alt+M", false);
        assert!(bad.contains("TRÙNG PHÍM"));
        assert!(to_wide(&bad).len() <= 128);
    }

    #[test]
    fn find_repo_root_ignores_userprofile_home() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("proj-home-{stamp}"));
        let fake_home = tmp.join("Users\\TestUser");
        let downloads = fake_home.join("Downloads");
        let real_repo = tmp.join("Projects\\my-app");

        std::fs::create_dir_all(fake_home.join(".claude")).unwrap();
        std::fs::create_dir_all(&downloads).unwrap();
        std::fs::create_dir_all(real_repo.join(".claude")).unwrap();

        // Downloads under fake_home must NOT resolve fake_home as a Project
        let resolved_home = resolve_project_dir_from_title_with_home(
            &format!("PowerShell — {}", downloads.display()),
            &[],
            Some(&fake_home),
        );
        assert_eq!(resolved_home, None);

        // Actual repo outside fake_home resolves cleanly
        let resolved_repo = resolve_project_dir_from_title_with_home(
            &format!("codex — {}", real_repo.display()),
            &[],
            Some(&fake_home),
        );
        assert_eq!(resolved_repo.as_deref(), Some(real_repo.as_path()));

        let from_ide = resolve_project_dir_from_title_with_home(
            "main.rs - my-app - Visual Studio Code",
            &[tmp.join("Projects").to_string_lossy().to_string()],
            Some(&fake_home),
        );
        assert_eq!(from_ide.as_deref(), Some(real_repo.as_path()));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn compute_outer_rect_for_client_scales_and_centers_without_clipping() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1400,
        };
        let style = 0x00C00000u32; // WS_CAPTION
        let ex_style = 0x00000100u32; // WS_EX_WINDOWEDGE
        let r96 = compute_outer_rect_for_client(work, 920, 580, 96, style, ex_style);
        assert!(r96.right - r96.left >= 920);
        assert!(r96.bottom - r96.top >= 580);

        let r144 = compute_outer_rect_for_client(work, 1380, 870, 144, style, ex_style);
        assert!(r144.right - r144.left >= 1380);
        assert!(r144.bottom - r144.top >= 870);
    }

    #[test]
    fn plain_text_clipboard_format_filter_allows_only_text_formats() {
        for fmt in [1u32, 7, 13, 16] {
            assert!(
                is_plain_text_clipboard_format(fmt),
                "expected plain text format {fmt} to be allowed"
            );
        }
        for fmt in [2u32, 8, 15, 49152] {
            assert!(
                !is_plain_text_clipboard_format(fmt),
                "expected non-text format {fmt} to be rejected"
            );
        }
    }

    #[test]
    fn resolve_project_dir_rejects_drive_relative_token() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("proj-drive-rel-{stamp}"));
        let root = tmp.join("ws");
        let repo = root.join("my-app");
        std::fs::create_dir_all(repo.join(".git")).unwrap();

        let roots = vec![root.to_string_lossy().to_string()];
        assert_eq!(
            resolve_project_dir_from_title_with_home("C:foo - Terminal", &roots, None),
            None
        );
        assert_eq!(
            resolve_project_dir_from_title_with_home("my-app - Terminal", &roots, None)
                .as_deref(),
            Some(repo.as_path())
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn should_auto_peek_blocks_terminal_hosts_and_busy_state() {
        let empty: Vec<String> = Vec::new();
        assert!(!should_auto_peek(false, "Notepad.exe", &empty, false));
        assert!(!should_auto_peek(true, "Notepad.exe", &empty, true));
        assert!(!should_auto_peek(true, "WindowsTerminal.exe", &empty, false));
        assert!(!should_auto_peek(true, "windowsterminal.exe", &empty, false));
        assert!(!should_auto_peek(true, "pwsh.exe", &empty, false));
        assert!(should_auto_peek(true, "Notepad.exe", &empty, false));

        let custom = vec!["Orca.exe".to_string(), "Code.exe".to_string()];
        assert!(!should_auto_peek(true, "Orca.exe", &custom, false));
        assert!(!should_auto_peek(true, "code.exe", &custom, false));
        assert!(should_auto_peek(true, "Slack.exe", &custom, false));
    }

    #[test]
    fn key_input_sets_extended_flag_for_navigation_keys() {
        for vk in [VK_HOME, VK_LEFT, VK_RIGHT] {
            let down = key_input(vk, false);
            let up = key_input(vk, true);
            unsafe {
                assert_ne!(down.Anonymous.ki.dwFlags & KEYEVENTF_EXTENDEDKEY, 0);
                assert_ne!(up.Anonymous.ki.dwFlags & KEYEVENTF_EXTENDEDKEY, 0);
                assert_ne!(up.Anonymous.ki.dwFlags & KEYEVENTF_KEYUP, 0);
            }
        }
        let plain = key_input(VK_RETURN, false);
        unsafe {
            assert_eq!(plain.Anonymous.ki.dwFlags & KEYEVENTF_EXTENDEDKEY, 0);
        }
    }

    #[test]
    fn compute_codex_auto_tab_paste_preserves_smart_cursor_gap() {
        assert_eq!(
            compute_codex_auto_tab_paste("--hard --tdd ", 13),
            (" --hard --tdd ".to_string(), 14)
        );
        assert_eq!(
            compute_codex_auto_tab_paste("--hard", 0),
            ("--hard".to_string(), 0)
        );
    }
}
