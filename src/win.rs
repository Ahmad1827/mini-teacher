//! Small wrappers around the Windows calls the app needs.
use mini_teacher::art::{Canvas, BLACK, CLEAR};
use std::{
    ffi::c_void,
    mem::size_of,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            Com::{CoInitializeEx, COINIT_APARTMENTTHREADED},
            Diagnostics::ToolHelp::*,
            Registry::*,
            SystemInformation::GetTickCount,
            Threading::{OpenProcess, QueryFullProcessImageNameW, CREATE_NO_WINDOW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Input::{
                KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN},
                *,
            },
            Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
};

pub fn com_init() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// Time since the last key, mouse or pen input anywhere.
pub fn idle() -> Duration {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut i).as_bool() {
            return Duration::ZERO;
        }
        Duration::from_millis(GetTickCount().wrapping_sub(i.dwTime) as u64)
    }
}

pub fn mouse() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

/// The program whose window is in front, like "code.exe".
pub fn in_front() -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let (mut buf, mut len) = ([0u16; 512], 512);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(p);
        let path = String::from_utf16_lossy(&buf[..if ok { len as usize } else { 0 }]);
        path.rsplit('\\').next().unwrap_or("").to_lowercase()
    }
}

pub fn is_running(programs: &[&str]) -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut p).is_ok();
        let mut found = false;
        while more && !found {
            let end = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            let name = String::from_utf16_lossy(&p.szExeFile[..end]);
            found = programs.iter().any(|x| name.eq_ignore_ascii_case(x));
            more = Process32NextW(snap, &mut p).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

fn wsl(args: &[&str]) -> String {
    let run = Command::new("wsl.exe").args(args).env("WSL_UTF8", "1").creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).output();
    run.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Linux systems that are running now. Asking does not start any.
pub fn wsl_running() -> Vec<String> {
    wsl(&["--list", "--running", "--quiet"]).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

/// Its home folder, as Windows sees it.
pub fn wsl_home(distro: &str) -> Option<PathBuf> {
    let home = wsl(&["-d", distro, "-e", "sh", "-c", "echo $HOME"]);
    home.starts_with('/').then(|| PathBuf::from(wsl_disk(distro) + &home.replace('/', r"\")))
}

pub fn wsl_disk(distro: &str) -> String {
    format!(r"\\wsl.localhost\{distro}")
}

/// Get WM_INPUT for every key press, whatever window is in front.
pub fn hear_keys(hwnd: HWND) {
    let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
    let _ = unsafe { RegisterRawInputDevices(&[keyboard], size_of::<RAWINPUTDEVICE>() as u32) };
}

/// The key in a WM_INPUT message, and whether it went down.
pub fn key(l: LPARAM) -> Option<(u16, bool)> {
    let (mut raw, mut size) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
    unsafe {
        let got = GetRawInputData(HRAWINPUT(l.0 as *mut c_void), RID_INPUT, Some(&mut raw as *mut _ as *mut c_void), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        if got == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD.0 {
            return None;
        }
        let k = raw.data.keyboard;
        Some((k.VKey, matches!(k.Message, WM_KEYDOWN | WM_SYSKEYDOWN)))
    }
}

/// Whether pressing this key now writes something, unlike an arrow or Ctrl+V.
pub fn writes(key: u16) -> bool {
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) < 0 };
    let plain = matches!(key, 0x09 | 0x0D | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 | 0xE7);
    // AltGr looks like Ctrl and Alt together
    plain && held(VK_CONTROL) == held(VK_MENU) && !held(VK_LWIN) && !held(VK_RWIN)
}

/// What the window in front has in its title bar.
pub fn title() -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(GetForegroundWindow(), &mut buf) };
    String::from_utf16_lossy(&buf[..len as usize])
}

/// The part of the nearest screen that the taskbar leaves free.
pub fn work_area(p: Option<POINT>) -> RECT {
    unsafe {
        let m = match p {
            Some(p) => MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY),
        };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut info);
        info.rcWork
    }
}

/// Shows the desktop, and lets clicks through. No theme uses this colour.
const NOTHING: u32 = 0x00FF_00FE;

/// Black and white art needs no blending, only one see-through colour. Unlike per-pixel blending,
/// this lets Windows leave the window out of screen sharing.
pub fn see_through(hwnd: HWND) {
    let bgr = COLORREF((NOTHING & 0xFF) << 16 | (NOTHING & 0xFF00) | NOTHING >> 16);
    let _ = unsafe { SetLayeredWindowAttributes(hwnd, bgr, 255, LWA_COLORKEY) };
}

/// Paint a canvas over the whole window, enlarged, with (paper, ink) as 0xRRGGBB.
pub fn paint(dc: HDC, canvas: &Canvas, scale: i32, (paper, ink): (u32, u32)) {
    let bits: Vec<u32> = canvas.px.iter().map(|p| match *p { CLEAR => NOTHING, BLACK => ink, _ => paper }).collect();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: canvas.w,
            biHeight: -canvas.h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        SetStretchBltMode(dc, COLORONCOLOR);
        StretchDIBits(dc, 0, 0, canvas.w * scale, canvas.h * scale, 0, 0, canvas.w, canvas.h, Some(bits.as_ptr() as *const c_void), &info, DIB_RGB_COLORS, SRCCOPY);
    }
}

pub fn open_file(path: &std::path::Path) -> bool {
    let path = HSTRING::from(path);
    unsafe { ShellExecuteW(None, w!("open"), &path, None, None, SW_SHOWNORMAL).0 as isize > 32 }
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("MiniTeacher");

pub fn autostart() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None).is_ok() }
}

/// Starts a copy kept in the user's local app folder, so moving the original does no harm.
pub fn set_autostart(on: bool) -> std::result::Result<(), String> {
    unsafe {
        if !on {
            return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME).ok().map_err(|e| e.message());
        }
        let home = install().map_err(|e| e.to_string())?;
        let cmd = HSTRING::from(format!("\"{}\"", home.display()));
        let size = (cmd.len() as u32 + 1) * 2;
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(cmd.as_ptr() as *const c_void), size).ok().map_err(|e| e.message())
    }
}

/// Copy this exe to its fixed home (or do nothing if this is that copy).
pub fn install() -> std::io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or(std::io::ErrorKind::NotFound)?;
    let home = PathBuf::from(base).join("MiniTeacher").join("MiniTeacher.exe");
    let me = std::env::current_exe()?;
    if me != home {
        std::fs::create_dir_all(home.with_file_name(""))?;
        std::fs::copy(me, &home)?;
    }
    Ok(home)
}

/// Go on as the copy in the fixed home, which this also updates. The file that was opened may be on a
/// disk that goes away, like WSL's. False if this is that copy already, or if it did not work.
pub fn move_in() -> bool {
    const MOVED: &str = "--moved";
    if std::env::args().any(|a| a == MOVED) {
        return false;
    }
    let (Ok(me), Ok(home)) = (std::env::current_exe(), install()) else { return false };
    me != home && Command::new(home).arg(MOVED).spawn().is_ok()
}
