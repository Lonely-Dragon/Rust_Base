// windows_enum.rs — 窗口/进程枚举（移植自 txgxgj）：
// 顶层窗口（含后台/最小化）+ 无窗口的后台程序，一并返回供「选择窗口」页检索。

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::System::ProcessStatus::{EnumProcesses, K32GetProcessImageFileNameW};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowPlacement, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, WINDOWPLACEMENT,
};

#[derive(Debug, Clone, Serialize)]
pub struct WindowInfo {
    /// 0 表示没有窗口的后台程序。
    pub hwnd: isize,
    pub title: String,
    pub exe: String,
    pub w: i32,
    pub h: i32,
    /// 当前可见（前台显示的窗口）。
    pub visible: bool,
    /// 后台窗口或后台进程。
    pub background: bool,
    /// 是否有可操作的窗口句柄。
    pub connected: bool,
}

#[derive(Debug, Clone)]
struct RawWindow {
    hwnd: isize,
    pid: u32,
    title: String,
    w: i32,
    h: i32,
    visible: bool,
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let storage = &mut *(lparam.0 as *mut Vec<RawWindow>);
        if hwnd.0.is_null() {
            return BOOL(1);
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));

        let visible = IsWindowVisible(hwnd).as_bool();
        let minimized = IsIconic(hwnd).as_bool();

        let len = GetWindowTextLengthW(hwnd);
        let mut title = String::new();
        if len > 0 {
            let mut buf = vec![0u16; (len + 1) as usize];
            let n = GetWindowTextW(hwnd, &mut buf);
            if n > 0 {
                title = String::from_utf16_lossy(&buf[..n as usize]);
            }
        }
        let title = title.trim().to_string();

        // 最小化的窗口用还原后的尺寸，否则会被误判成一条细线而漏掉。
        let (w, h) = if minimized {
            let mut placement = WINDOWPLACEMENT::default();
            placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(hwnd, &mut placement).is_ok() {
                ((placement.rcNormalPosition.right - placement.rcNormalPosition.left).max(0),
                 (placement.rcNormalPosition.bottom - placement.rcNormalPosition.top).max(0))
            } else {
                (0, 0)
            }
        } else {
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return BOOL(1);
            }
            ((rect.right - rect.left).max(0), (rect.bottom - rect.top).max(0))
        };
        if w < 100 || h < 100 {
            return BOOL(1);
        }

        // 只保留有标题的窗口，避免把各种不可见的辅助消息窗口都列出来。
        if title.is_empty() {
            return BOOL(1);
        }
        let lower = title.to_lowercase();
        let skip = [
            "program manager", "default ime", "msctfime ui", "windows input experience",
            "taskbar", "start menu", "search", "cicero", "gdi+ window", "ime",
            "microsoft text input application", "hidden window", "nvcontainer",
        ];
        if skip.iter().any(|item| lower.contains(item)) {
            return BOOL(1);
        }

        storage.push(RawWindow { hwnd: hwnd.0 as isize, pid, title, w, h, visible });
        BOOL(1)
    }
}

/// 顶层窗口（含后台/最小化窗口） + 正在运行的程序，一并返回。
pub fn enum_windows() -> Vec<WindowInfo> {
    let mut raw: Vec<RawWindow> = Vec::new();
    let parameter = LPARAM(&mut raw as *mut _ as isize);
    unsafe {
        let _ = EnumWindows(Some(collect), parameter);
    }

    let processes = enumerate_processes();
    let names: HashMap<u32, String> = processes.iter().cloned().collect();

    let mut by_pid: HashMap<u32, Vec<RawWindow>> = HashMap::new();
    for window in raw {
        by_pid.entry(window.pid).or_default().push(window);
    }

    let mut out: Vec<WindowInfo> = Vec::new();

    // 有窗口的进程：可见窗口全部列出，否则只列出一个代表窗口（后台窗口）。
    for (pid, windows) in &by_pid {
        let exe = names.get(pid).cloned().unwrap_or_default();
        let visible: Vec<&RawWindow> = windows.iter().filter(|w| w.visible).collect();
        if !visible.is_empty() {
            for window in visible {
                out.push(WindowInfo {
                    hwnd: window.hwnd,
                    title: window.title.clone(),
                    exe: exe.clone(),
                    w: window.w,
                    h: window.h,
                    visible: true,
                    background: false,
                    connected: true,
                });
            }
        } else if let Some(window) = windows.iter().max_by_key(|w| w.w as i64 * w.h as i64) {
            out.push(WindowInfo {
                hwnd: window.hwnd,
                title: window.title.clone(),
                exe: exe.clone(),
                w: window.w,
                h: window.h,
                visible: false,
                background: true,
                connected: true,
            });
        }
    }

    // 完全没有窗口的后台程序。
    let with_windows: HashSet<u32> = by_pid.keys().copied().collect();
    for (pid, exe) in &processes {
        if with_windows.contains(pid) {
            continue;
        }
        out.push(WindowInfo {
            hwnd: 0,
            title: exe.clone(),
            exe: exe.clone(),
            w: 0,
            h: 0,
            visible: false,
            background: true,
            connected: false,
        });
    }

    // 前台窗口 → 后台窗口 → 后台进程，同组内按进程名排序。
    out.sort_by(|a, b| {
        let group = |w: &WindowInfo| if w.hwnd == 0 { 2 } else if w.background { 1 } else { 0 };
        group(a)
            .cmp(&group(b))
            .then_with(|| a.exe.to_lowercase().cmp(&b.exe.to_lowercase()))
            .then_with(|| a.title.cmp(&b.title))
    });
    out
}

#[allow(dead_code)]
pub fn filter<'a>(items: &'a [WindowInfo], query: &str) -> Vec<&'a WindowInfo> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return items.iter().collect();
    }
    items.iter().filter(|window| {
        window.title.to_lowercase().contains(&query) || window.exe.to_lowercase().contains(&query)
    }).collect()
}

fn enumerate_processes() -> Vec<(u32, String)> {
    let mut pids = vec![0u32; 4096];
    let mut needed = 0u32;
    unsafe {
        if EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut needed).is_err() {
            return Vec::new();
        }
    }
    let count = (needed as usize / 4).min(pids.len());
    let mut out = Vec::new();
    for &pid in &pids[..count] {
        if pid == 0 {
            continue;
        }
        if let Some(name) = process_name(pid) {
            out.push((pid, name));
        }
    }
    out
}

fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = vec![0u16; 512];
        let length = K32GetProcessImageFileNameW(process, &mut buffer);
        let _ = CloseHandle(process);
        if length == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        Some(path.rsplit(['\\', '/']).next().unwrap_or(&path).to_owned())
    }
}

// ---------- Tauri command ----------

#[tauri::command]
pub fn windows_refresh() -> Vec<WindowInfo> {
    enum_windows()
}
