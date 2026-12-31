//! Zero-dependency Win32 `ReadDirectoryChangesW` background directory watcher.
//! Sleeps at 0% CPU when idle, debounces bursts over 150 ms, caps handles under
//! `MAXIMUM_WAIT_OBJECTS` (64), cancels pending overlapped I/O cleanly via `CancelIoEx`,
//! and ignores `.tmp` / self-written config or state updates.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_NOTIFY_ENUM_DIR, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects,
};

const MAX_WATCHED_DIRS: usize = 60; // Strictly < MAXIMUM_WAIT_OBJECTS (64) minus control event.
const DEBOUNCE_MS: u32 = 150;
const NOTIFY_BUF_BYTES: usize = 16 * 1024;

#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatcherEvent {
    SkillsChanged,
    ConfigOrLocaleChanged,
    ExternalStateChanged,
}

enum WatcherCmd {
    Reconcile {
        skill_dirs: Vec<PathBuf>,
        config_dir: PathBuf,
    },
    Shutdown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WatchKind {
    SkillDir,
    ConfigDir,
}

#[repr(C, align(4))]
struct AlignedNotifyBuf([u8; NOTIFY_BUF_BYTES]);

struct WatchEntry {
    kind: WatchKind,
    dir_handle: HANDLE,
    event_handle: HANDLE,
    overlapped: Box<OVERLAPPED>,
    buffer: Box<AlignedNotifyBuf>,
    armed: bool,
}

impl WatchEntry {
    fn open(path: &Path, kind: WatchKind) -> Option<Self> {
        let s = path.to_string_lossy();
        if s.starts_with("\\\\") || s.starts_with("//") || !path.is_dir() {
            return None;
        }
        let mut wide: Vec<u16> = OsStr::new(path).encode_wide().collect();
        wide.push(0);
        let dir_handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_LIST_DIRECTORY,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if dir_handle == INVALID_HANDLE_VALUE || dir_handle.is_null() {
            return None;
        }
        let event_handle = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event_handle.is_null() {
            unsafe {
                CloseHandle(dir_handle);
            }
            return None;
        }
        let mut overlapped = Box::new(unsafe { std::mem::zeroed::<OVERLAPPED>() });
        overlapped.hEvent = event_handle;

        let mut entry = Self {
            kind,
            dir_handle,
            event_handle,
            overlapped,
            buffer: Box::new(AlignedNotifyBuf([0u8; NOTIFY_BUF_BYTES])),
            armed: false,
        };
        if entry.arm() {
            Some(entry)
        } else {
            drop(entry);
            None
        }
    }

    fn arm(&mut self) -> bool {
        self.armed = false;
        unsafe {
            ResetEvent(self.event_handle);
            *self.overlapped = std::mem::zeroed::<OVERLAPPED>();
            self.overlapped.hEvent = self.event_handle;
        }
        let subtree = if self.kind == WatchKind::SkillDir { 1 } else { 0 };
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE
            | FILE_NOTIFY_CHANGE_SIZE;
        let ok = unsafe {
            ReadDirectoryChangesW(
                self.dir_handle,
                self.buffer.0.as_mut_ptr() as *mut _,
                self.buffer.0.len() as u32,
                subtree,
                filter,
                null_mut(),
                self.overlapped.as_mut(),
                None,
            ) != 0
        };
        if ok {
            self.armed = true;
            return true;
        }
        let err = unsafe { GetLastError() };
        if err == ERROR_IO_PENDING {
            self.armed = true;
            true
        } else {
            false
        }
    }

    fn cancel_and_drain(&mut self) {
        if self.armed {
            unsafe {
                let _ = CancelIoEx(self.dir_handle, self.overlapped.as_mut());
                let mut transferred = 0u32;
                let _ = GetOverlappedResult(
                    self.dir_handle,
                    self.overlapped.as_mut(),
                    &mut transferred,
                    1,
                );
            }
            self.armed = false;
        }
    }
}

impl Drop for WatchEntry {
    fn drop(&mut self) {
        self.cancel_and_drain();
        unsafe {
            CloseHandle(self.event_handle);
            CloseHandle(self.dir_handle);
        }
    }
}

pub struct DirWatcher {
    cmd_tx: Sender<WatcherCmd>,
    control_event: isize,
    thread: Option<JoinHandle<()>>,
}

impl DirWatcher {
    pub fn start(
        skill_dirs: Vec<PathBuf>,
        config_path: PathBuf,
        out_tx: smol::channel::Sender<WatcherEvent>,
    ) -> Option<Self> {
        let control_event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if control_event.is_null() {
            return None;
        }
        let (cmd_tx, cmd_rx) = mpsc::channel::<WatcherCmd>();
        let config_dir = config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let ctrl_raw = control_event as usize;

        let thread = match std::thread::Builder::new()
            .name("skill-dir-watcher".to_string())
            .spawn(move || {
                watcher_loop(
                    ctrl_raw as HANDLE,
                    cmd_rx,
                    skill_dirs,
                    config_dir,
                    config_path,
                    out_tx,
                );
            })
        {
            Ok(t) => t,
            Err(_) => {
                unsafe {
                    CloseHandle(control_event);
                }
                return None;
            }
        };

        Some(Self {
            cmd_tx,
            control_event: control_event as isize,
            thread: Some(thread),
        })
    }

    pub fn reconcile(&self, skill_dirs: Vec<PathBuf>, config_dir: PathBuf) {
        let _ = self.cmd_tx.send(WatcherCmd::Reconcile {
            skill_dirs,
            config_dir,
        });
        if self.control_event != 0 {
            unsafe {
                let _ = SetEvent(self.control_event as HANDLE);
            }
        }
    }

    pub fn shutdown(&mut self) {
        let _ = self.cmd_tx.send(WatcherCmd::Shutdown);
        if self.control_event != 0 {
            unsafe {
                let _ = SetEvent(self.control_event as HANDLE);
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        if self.control_event != 0 {
            unsafe {
                CloseHandle(self.control_event as HANDLE);
            }
            self.control_event = 0;
        }
    }
}

impl Drop for DirWatcher {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Default)]
struct PendingFlags {
    skills: bool,
    config_or_locale: bool,
    external_state: bool,
}

impl PendingFlags {
    fn any(&self) -> bool {
        self.skills || self.config_or_locale || self.external_state
    }
}

fn mark_dirty_for_kind(kind: WatchKind, pending: &mut PendingFlags) {
    match kind {
        WatchKind::SkillDir => pending.skills = true,
        WatchKind::ConfigDir => {
            pending.config_or_locale = true;
            pending.external_state = true;
        }
    }
}

fn parse_notify_filenames(buf: &[u8], bytes_len: usize) -> Vec<String> {
    let mut names = Vec::new();
    let mut offset = 0usize;
    let limit = bytes_len.min(buf.len());
    let name_offset = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileName);
    let len_offset = std::mem::offset_of!(FILE_NOTIFY_INFORMATION, FileNameLength);
    while offset.checked_add(name_offset).is_some_and(|end| end <= limit) {
        let next_entry_offset =
            unsafe { std::ptr::read_unaligned(buf.as_ptr().add(offset) as *const u32) } as usize;
        let name_bytes = unsafe {
            std::ptr::read_unaligned(buf.as_ptr().add(offset + len_offset) as *const u32)
        } as usize;
        let Some(name_start) = offset.checked_add(name_offset) else {
            break;
        };
        let Some(name_end) = name_start.checked_add(name_bytes) else {
            break;
        };
        if name_bytes >= 2 && name_end <= limit {
            let u16s: Vec<u16> = buf[name_start..name_end]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            names.push(String::from_utf16_lossy(&u16s));
        }
        if next_entry_offset == 0 || next_entry_offset < name_offset {
            break;
        }
        let Some(next_off) = offset.checked_add(next_entry_offset) else {
            break;
        };
        offset = next_off;
    }
    names
}

fn classify_config_dir_changes(
    buf: &[u8],
    bytes_len: usize,
    config_path: &Path,
    pending: &mut PendingFlags,
) {
    let names = parse_notify_filenames(buf, bytes_len);
    let state_path = crate::config::resolve_state_path(config_path);
    for rel in names {
        let lower = rel.to_ascii_lowercase();
        if lower.ends_with(".tmp") {
            continue;
        }
        let file_only = Path::new(&lower)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if file_only == "config.json" {
            if !crate::config::is_expected_self_write(config_path, false) {
                pending.config_or_locale = true;
            }
        } else if file_only == "vi-map.json" {
            pending.config_or_locale = true;
        } else if file_only == "state.json"
            && !crate::config::is_expected_self_write(&state_path, true)
        {
            pending.external_state = true;
        }
    }
}

fn build_watches(skill_dirs: &[PathBuf], config_dir: &Path) -> Vec<WatchEntry> {
    let mut watches = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(cfg_entry) = WatchEntry::open(config_dir, WatchKind::ConfigDir) {
        seen.insert(config_dir.to_string_lossy().to_ascii_lowercase());
        watches.push(cfg_entry);
    }
    for dir in skill_dirs {
        if watches.len() >= MAX_WATCHED_DIRS {
            break;
        }
        let key = dir.to_string_lossy().to_ascii_lowercase();
        if seen.contains(&key) {
            continue;
        }
        if let Some(entry) = WatchEntry::open(dir, WatchKind::SkillDir) {
            seen.insert(key);
            watches.push(entry);
        }
    }
    watches
}

fn watcher_loop(
    control_event: HANDLE,
    cmd_rx: Receiver<WatcherCmd>,
    initial_skill_dirs: Vec<PathBuf>,
    initial_config_dir: PathBuf,
    config_path: PathBuf,
    out_tx: smol::channel::Sender<WatcherEvent>,
) {
    let mut watches = build_watches(&initial_skill_dirs, &initial_config_dir);
    let mut pending = PendingFlags::default();

    loop {
        let mut handles: Vec<HANDLE> = Vec::with_capacity(watches.len() + 1);
        handles.push(control_event);
        for w in &watches {
            handles.push(w.event_handle);
        }
        let timeout = if pending.any() { DEBOUNCE_MS } else { INFINITE };
        let res = unsafe {
            WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, timeout)
        };

        if res == WAIT_TIMEOUT {
            if pending.skills {
                let _ = out_tx.send_blocking(WatcherEvent::SkillsChanged);
            }
            if pending.config_or_locale {
                let _ = out_tx.send_blocking(WatcherEvent::ConfigOrLocaleChanged);
            }
            if pending.external_state {
                let _ = out_tx.send_blocking(WatcherEvent::ExternalStateChanged);
            }
            pending = PendingFlags::default();
            continue;
        }

        if res == WAIT_OBJECT_0 {
            unsafe {
                let _ = ResetEvent(control_event);
            }
            let mut should_exit = false;
            while let Ok(cmd) = cmd_rx.try_recv() {
                match cmd {
                    WatcherCmd::Reconcile {
                        skill_dirs,
                        config_dir,
                    } => {
                        watches.clear(); // Drops & CancelIoEx cleanly before re-opening.
                        watches = build_watches(&skill_dirs, &config_dir);
                    }
                    WatcherCmd::Shutdown => {
                        should_exit = true;
                        break;
                    }
                }
            }
            if should_exit {
                break;
            }
            continue;
        }

        let idx_base = WAIT_OBJECT_0 + 1;
        if res >= idx_base && (res - idx_base) < watches.len() as u32 {
            let watch_idx = (res - idx_base) as usize;
            let mut transferred = 0u32;
            let ok = unsafe {
                GetOverlappedResult(
                    watches[watch_idx].dir_handle,
                    watches[watch_idx].overlapped.as_mut(),
                    &mut transferred,
                    0,
                ) != 0
            };
            watches[watch_idx].armed = false;
            if !ok {
                let err = unsafe { GetLastError() };
                if err == ERROR_NOTIFY_ENUM_DIR {
                    mark_dirty_for_kind(watches[watch_idx].kind, &mut pending);
                    if !watches[watch_idx].arm() {
                        watches.swap_remove(watch_idx);
                    }
                } else {
                    // Prune deleted / disconnected / non-NTFS watch handle to avoid 100% spin loop.
                    watches.swap_remove(watch_idx);
                }
                continue;
            }

            if transferred == 0 {
                // Win32 ReadDirectoryChangesW buffer overflow: mark dirty and re-arm.
                mark_dirty_for_kind(watches[watch_idx].kind, &mut pending);
                if !watches[watch_idx].arm() {
                    watches.swap_remove(watch_idx);
                }
                continue;
            }

            match watches[watch_idx].kind {
                WatchKind::SkillDir => {
                    pending.skills = true;
                }
                WatchKind::ConfigDir => {
                    let bytes_len = transferred as usize;
                    classify_config_dir_changes(
                        &watches[watch_idx].buffer.0[..],
                        bytes_len,
                        &config_path,
                        &mut pending,
                    );
                }
            }

            if !watches[watch_idx].arm() {
                watches.swap_remove(watch_idx);
            }
            continue;
        }

        // WAIT_FAILED or unexpected return: prune broken handles or sleep briefly instead of spinning.
        watches.retain(|w| w.armed);
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn watcher_detects_skill_edit_and_shuts_down_cleanly() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("watcher-test-{stamp}-{}", std::process::id()));
        let skills_dir = tmp.join("skills");
        let cfg_dir = tmp.join("cfg");
        fs::create_dir_all(skills_dir.join("demo")).unwrap();
        fs::create_dir_all(&cfg_dir).unwrap();
        let cfg_path = cfg_dir.join("config.json");
        fs::write(&cfg_path, "{}").unwrap();

        let (tx, rx) = smol::channel::unbounded();
        let mut watcher =
            DirWatcher::start(vec![skills_dir.clone()], cfg_path, tx).expect("start watcher");

        std::thread::sleep(Duration::from_millis(60));
        fs::write(
            skills_dir.join("demo").join("SKILL.md"),
            "---\nname: demo\ndescription: Hi\n---\n",
        )
        .unwrap();

        let ev = smol::block_on(async {
            smol::future::or(
                async { rx.recv().await.ok() },
                async {
                    smol::Timer::after(Duration::from_secs(3)).await;
                    None
                },
            )
            .await
        });
        assert_eq!(ev, Some(WatcherEvent::SkillsChanged));

        watcher.shutdown();
        let _ = fs::remove_dir_all(&tmp);
    }

    fn push_notify_record(out: &mut Vec<u8>, next_entry_offset: u32, name: &str) {
        let utf16: Vec<u16> = name.encode_utf16().collect();
        let name_bytes = (utf16.len() * 2) as u32;
        out.extend_from_slice(&next_entry_offset.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes()); // Action
        out.extend_from_slice(&name_bytes.to_le_bytes());
        for unit in utf16 {
            out.extend_from_slice(&unit.to_le_bytes());
        }
    }

    #[test]
    fn parse_notify_filenames_handles_unaligned_1char_multi_and_malformed() {
        // 1-char UTF-16 filename ("a"): 12-byte header + 2-byte name = 14-byte trailing record.
        let mut single = Vec::new();
        push_notify_record(&mut single, 0, "a");
        assert_eq!(single.len(), 14);
        assert_eq!(parse_notify_filenames(&single, single.len()), vec!["a"]);

        // Unaligned slice (&raw[1..]) with multi-entry records.
        let mut raw = vec![0xAAu8];
        let mut rec1 = Vec::new();
        push_notify_record(&mut rec1, 0, "config.json");
        while rec1.len() % 4 != 0 {
            rec1.push(0);
        }
        let rec1_len = rec1.len() as u32;
        rec1[0..4].copy_from_slice(&rec1_len.to_le_bytes());
        raw.extend_from_slice(&rec1);
        push_notify_record(&mut raw, 0, "b");
        let unaligned = &raw[1..];
        assert_eq!(
            parse_notify_filenames(unaligned, unaligned.len()),
            vec!["config.json", "b"]
        );

        // Malformed FileNameLength = u32::MAX and NextEntryOffset = u32::MAX must not panic.
        let mut bad_len = Vec::new();
        bad_len.extend_from_slice(&0u32.to_le_bytes());
        bad_len.extend_from_slice(&1u32.to_le_bytes());
        bad_len.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_notify_filenames(&bad_len, bad_len.len()).is_empty());

        let mut bad_next_small = Vec::new();
        push_notify_record(&mut bad_next_small, 4, "x"); // NextEntryOffset < name_offset (12)
        assert_eq!(
            parse_notify_filenames(&bad_next_small, bad_next_small.len()),
            vec!["x"]
        );

        let mut bad_next_huge = Vec::new();
        push_notify_record(&mut bad_next_huge, u32::MAX, "y");
        assert_eq!(
            parse_notify_filenames(&bad_next_huge, bad_next_huge.len()),
            vec!["y"]
        );
    }
}
