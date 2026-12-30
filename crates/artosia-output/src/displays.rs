//! Which screens exist right now, and which screen each output window belongs on.
//!
//! Rune lists the screens once at start. On Windows this module lists them again whenever the
//! system says the layout changed (`WM_DISPLAYCHANGE`, with a slow poll as a safety net) and
//! publishes the new list; the windows react in `placer.rs`. On a Mac and on Linux the same slow
//! look is the only one: winit 0.30 has no monitor-changed event and Rune does not expose its
//! monitor list after start.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use artosia_slides::frame::{ScreenPick, trace};

/// One screen, in desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Disp {
    /// The system's device name, such as `\\.\DISPLAY2`.
    pub name: String,
    /// The monitor itself, such as `\\?\DISPLAY#ACR0A1B#...`, which a choice is kept by: Windows
    /// hands the device names out again when screens come and go. The name where there is none.
    pub id: String,
    pub position: (i32, i32),
    pub size: (u32, u32),
    pub primary: bool,
    /// Physical pixels per point: 1.0 is 100%.
    pub scale: f32,
    /// Refreshes a second; 0 when the system does not say.
    pub rate: u32,
}

/// What the operator or the command line asked for, by the monitor's id or the screen's name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins {
    pub audience: Option<String>,
    pub stage: Option<String>,
    /// The stage view is wanted in a window where it has no screen.
    pub stage_window: bool,
    /// The projector is wanted in a window when no screen is left for it.
    pub here: bool,
    /// No projector at all.
    pub off: bool,
}

/// Where one window sits.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    /// An ordinary window on whatever screen is left.
    Window,
    /// Borderless and full-screen on this screen; `number` is its place in the list, from 1.
    Screen { number: usize, disp: Disp },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// None when no projector window is wanted: one screen and nobody asked for it.
    pub audience: Option<Spot>,
    /// None when the stage view is not wanted at all.
    pub stage: Option<Spot>,
    /// Indexes into the list, for `Hello`.
    pub audience_index: Option<usize>,
    pub stage_index: Option<usize>,
}

/// Decides where each window goes, like a slide show: with a second screen the projector takes
/// it full-screen, with one screen there is no projector window unless `here` asks for one. A
/// pinned screen is used while it exists. The stage view only exists on its own screen or when
/// `stage_window` asks for a window.
///
/// The first screen is never covered. It holds Artosia's own window, and a full-screen
/// projector over it, always on top, locks the volunteer out of the program: a pin on it is
/// passed over (owner, 2026-11-10: "cant return back to screen 1 as the app only"; on
/// 2026-11-11 a saved pin on screen 1 covered the owner's main screen at start).
pub fn plan(displays: &[Disp], pins: &Pins) -> Plan {
    let find = |name: &Option<String>| name.as_ref().and_then(|name| displays.iter().position(|disp| &disp.id == name || &disp.name == name)).filter(|index| !displays[*index].primary);
    let mut stage_index = find(&pins.stage);
    let audience_index = if pins.off {
        None
    } else {
        find(&pins.audience).or_else(|| displays.iter().enumerate().find(|(index, disp)| !disp.primary && Some(*index) != stage_index).map(|(index, _)| index))
    };
    // Two windows never share a screen: the projector keeps it.
    if stage_index.is_some() && stage_index == audience_index {
        stage_index = None;
    }
    let spot = |index: usize| Spot::Screen { number: index + 1, disp: displays[index].clone() };
    Plan {
        audience: match audience_index {
            Some(index) => Some(spot(index)),
            None if pins.here && !pins.off => Some(Spot::Window),
            None => None,
        },
        stage: match stage_index {
            Some(index) => Some(spot(index)),
            None if pins.stage_window => Some(Spot::Window),
            None => None,
        },
        audience_index,
        stage_index,
    }
}

/// The monitors that two choices stand for. A choice by number is one of a list that may have
/// held another screen: with either number past the end of this one, neither is believed. A
/// missing stage screen once made the projector's number the stage's, and the room saw the
/// band's view.
pub fn named(displays: &[Disp], audience: Option<ScreenPick>, stage: Option<ScreenPick>) -> (Option<String>, Option<String>) {
    let believed = [&audience, &stage].into_iter().flatten().all(|pick| match pick {
        ScreenPick::Number(number) => *number < displays.len(),
        ScreenPick::Id(_) => true,
    });
    let name = |pick: Option<ScreenPick>| match pick? {
        ScreenPick::Id(id) => Some(id),
        ScreenPick::Number(number) if believed => displays.get(number).map(|disp| disp.id.clone()),
        ScreenPick::Number(_) => None,
    };
    (name(audience), name(stage))
}

static PINS: Mutex<Option<Pins>> = Mutex::new(None);

/// What was asked for last.
pub fn pins() -> Pins {
    PINS.lock().ok().and_then(|pins| pins.clone()).unwrap_or_default()
}

/// Replaces what is asked for and makes the windows react.
pub fn set_pins(pins: Pins, wake: fn()) {
    if let Ok(mut stored) = PINS.lock() {
        *stored = Some(pins);
    }
    EPOCH.fetch_add(1, Ordering::AcqRel);
    wake();
}

static LAYOUT: Mutex<Vec<Disp>> = Mutex::new(Vec::new());
static EPOCH: AtomicU64 = AtomicU64::new(0);
static CHANGED_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// The newest list of screens.
pub fn current() -> Vec<Disp> {
    LAYOUT.lock().map(|list| list.clone()).unwrap_or_default()
}

/// Counts the changes seen so far; a window compares it with the one it last acted on.
pub fn epoch() -> u64 {
    EPOCH.load(Ordering::Acquire)
}

/// When the newest change was noticed, for measuring how long the room waited.
pub fn changed_at() -> Option<Instant> {
    CHANGED_AT.lock().ok().and_then(|at| *at)
}

/// Stores a new list; true when it differs from the one before.
fn publish(list: Vec<Disp>, reason: &str, wake: fn()) -> bool {
    let Ok(mut stored) = LAYOUT.lock() else { return false };
    if *stored == list {
        return false;
    }
    trace(|| format!("displays changed ({reason}): {} -> {}", describe(&stored), describe(&list)));
    *stored = list;
    drop(stored);
    if let Ok(mut at) = CHANGED_AT.lock() {
        *at = Some(Instant::now());
    }
    EPOCH.fetch_add(1, Ordering::AcqRel);
    wake();
    true
}

pub fn describe(list: &[Disp]) -> String {
    let parts: Vec<String> = list
        .iter()
        .map(|disp| format!("{} {}x{}@{},{} x{} {} Hz{}", disp.name, disp.size.0, disp.size.1, disp.position.0, disp.position.1, disp.scale, disp.rate, if disp.primary { " primary" } else { "" }))
        .collect();
    if parts.is_empty() { "no screens".to_string() } else { parts.join(" | ") }
}

/// Screens named in the file `ARTOSIA_HIDE_DISPLAYS_FILE` (one per line) are left out of the
/// list, so a test can unplug and replug a screen without touching the real one. Unset in use.
fn hidden_by_test() -> Vec<String> {
    let Some(path) = std::env::var_os("ARTOSIA_HIDE_DISPLAYS_FILE") else { return Vec::new() };
    std::fs::read_to_string(path).map(|text| text.lines().map(|line| line.trim().to_string()).filter(|line| !line.is_empty()).collect()).unwrap_or_default()
}

fn test_mode() -> bool {
    std::env::var_os("ARTOSIA_HIDE_DISPLAYS_FILE").is_some()
}

/// Lists the screens now, or None where this system cannot be asked.
pub fn enumerate() -> Option<Vec<Disp>> {
    let mut list = sys::enumerate()?;
    let hidden = hidden_by_test();
    list.retain(|disp| !hidden.contains(&disp.name));
    // The primary screen comes first, then the rest by position, so numbers stay steady.
    list.sort_by_key(|disp| (!disp.primary, disp.position));
    Some(list)
}

/// Puts the start list in place and begins watching. `wake` runs after every change, from the
/// watcher's thread.
pub fn watch(start: Vec<Disp>, wake: fn()) {
    if let Ok(mut stored) = LAYOUT.lock() {
        *stored = start;
    }
    sys::watch(wake);
}

fn rescan(reason: &str, wake: fn()) {
    if let Some(list) = enumerate() {
        publish(list, reason, wake);
    }
}

#[cfg(windows)]
mod sys {
    use super::{Disp, rescan, test_mode};
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, SetTimer, TranslateMessage, WM_DISPLAYCHANGE, WM_TIMER,
        WNDCLASSW,
    };

    /// The window class of the hidden window that receives `WM_DISPLAYCHANGE`.
    pub const CLASS: &str = "ArtosiaDisplayWatch";
    const MONITORINFOF_PRIMARY: u32 = 1;

    static WAKE: OnceLock<fn()> = OnceLock::new();

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The rate the screen runs at now. Windows cuts 59.94 to 59 and 143.9 to 143; the whole
    /// number just above is what the screen is called.
    fn rate_of(device: &[u16; 32]) -> u32 {
        let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        // SAFETY: `device` ends with a zero and `mode` says its own size.
        if unsafe { EnumDisplaySettingsW(device.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) } == 0 {
            return 0;
        }
        match mode.dmDisplayFrequency {
            // "The hardware's default rate", which is no number.
            0 | 1 => 0,
            rate @ (23 | 29 | 47 | 59 | 71 | 119 | 143) => rate + 1,
            rate => rate,
        }
    }

    /// The monitor on `device`, by the name that stays its own: OBS keeps its choice of a
    /// monitor the same way (`duplicator-monitor-capture.c`).
    fn monitor_on(device: &[u16; 32]) -> Option<String> {
        const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;
        let mut found = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: `device` ends with a zero and `found` says its own size.
        if unsafe { EnumDisplayDevicesW(device.as_ptr(), 0, &mut found, EDD_GET_DEVICE_INTERFACE_NAME) } == 0 {
            return None;
        }
        let end = found.DeviceID.iter().position(|c| *c == 0).unwrap_or(found.DeviceID.len());
        Some(String::from_utf16_lossy(&found.DeviceID[..end])).filter(|id| !id.is_empty())
    }

    unsafe extern "system" fn collect(monitor: HMONITOR, _dc: HDC, _rect: *mut RECT, data: LPARAM) -> i32 {
        // SAFETY: `data` is the `Vec` that `enumerate` passed in and keeps alive for the call.
        let list = unsafe { &mut *(data as *mut Vec<Disp>) };
        let mut info = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, szDevice: [0; 32] };
        // SAFETY: `info` is a MONITORINFOEXW whose size is set, which GetMonitorInfoW accepts.
        if unsafe { GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>()) } != 0 {
            let rect = info.monitorInfo.rcMonitor;
            let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
            // SAFETY: plain query with two out values.
            let known = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) } == 0;
            let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
            let name = String::from_utf16_lossy(&info.szDevice[..end]);
            list.push(Disp {
                id: monitor_on(&info.szDevice).unwrap_or_else(|| name.clone()),
                name,
                position: (rect.left, rect.top),
                size: ((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32),
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                scale: if known { dpi_x as f32 / 96.0 } else { 1.0 },
                rate: rate_of(&info.szDevice),
            });
        }
        1
    }

    pub fn enumerate() -> Option<Vec<Disp>> {
        // Without this the sizes are the scaled ones; winit asks for the same awareness later.
        // SAFETY: a process-wide setting that fails harmlessly when it is already made.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let mut list: Vec<Disp> = Vec::new();
        // SAFETY: the callback only writes to `list`, which outlives the call.
        let ok = unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect), (&mut list as *mut Vec<Disp>) as LPARAM) };
        (ok != 0 && !list.is_empty()).then_some(list)
    }

    unsafe extern "system" fn proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let wake = WAKE.get().copied();
        match (message, wake) {
            (WM_DISPLAYCHANGE, Some(wake)) => {
                artosia_slides::frame::trace(|| format!("WM_DISPLAYCHANGE received, {}x{} bits {}", lparam & 0xffff, (lparam >> 16) & 0xffff, wparam));
                rescan("WM_DISPLAYCHANGE", wake)
            }
            (WM_TIMER, Some(wake)) => rescan("poll", wake),
            _ => {}
        }
        // SAFETY: forwards the message this window procedure received, unchanged.
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    /// Takes the window off the taskbar and out of Alt-Tab, as a slide show is, for as long as
    /// it lives. Call it while the window is hidden: Windows only updates the taskbar on a show.
    ///
    /// Setting the style once does not last. winit writes the whole style anew, with
    /// `WS_EX_APPWINDOW`, on every show, move to the front or change of border
    /// (`WindowFlags::apply_diff`), so each write is corrected before Windows takes it.
    pub fn hide_from_taskbar(hwnd: isize) {
        use windows_sys::Win32::UI::Shell::SetWindowSubclass;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW};
        let hwnd = hwnd as HWND;
        // SAFETY: a window of this process, from the thread that owns it; `keep_off` lives as long as the program.
        unsafe {
            if SetWindowSubclass(hwnd, Some(keep_off), 1, 0) == 0 {
                artosia_slides::frame::trace(|| "taskbar: the window could not be watched".to_string());
            }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, off_taskbar(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32) as isize);
        }
    }

    fn off_taskbar(style: u32) -> u32 {
        use windows_sys::Win32::UI::WindowsAndMessaging::{WS_EX_APPWINDOW, WS_EX_TOOLWINDOW};
        (style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
    }

    unsafe extern "system" fn keep_off(hwnd: HWND, message: u32, wparam: usize, lparam: isize, id: usize, _: usize) -> isize {
        use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
        use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetForegroundWindow, STYLESTRUCT, SWP_SHOWWINDOW, SetForegroundWindow, WINDOWPOS, WM_NCDESTROY, WM_SHOWWINDOW, WM_STYLECHANGING, WM_WINDOWPOSCHANGED};
        /// The window that had the keyboard when one of these was about to come on screen.
        static BEFORE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
        use std::sync::atomic::Ordering::Relaxed;
        // SAFETY: Windows calls this on the window's own thread, and `lparam` of WM_STYLECHANGING
        // points to a STYLESTRUCT, that the receiver may change, and of WM_WINDOWPOSCHANGED to a WINDOWPOS.
        unsafe {
            if message == WM_SHOWWINDOW && wparam != 0 {
                BEFORE.store(GetForegroundWindow() as isize, Relaxed);
            }
            let done = DefSubclassProc(hwnd, message, wparam, lparam);
            if message == WM_STYLECHANGING && wparam as i32 == GWL_EXSTYLE && lparam != 0 {
                let styles = &mut *(lparam as *mut STYLESTRUCT);
                styles.styleNew = off_taskbar(styles.styleNew);
            } else if message == WM_WINDOWPOSCHANGED && lparam != 0 && (*(lparam as *const WINDOWPOS)).flags & SWP_SHOWWINDOW != 0 {
                // Coming on screen takes the keyboard, and no flag of a show stops that: the keys go
                // back to the window that had them, the operator's as a rule.
                let before = BEFORE.swap(0, Relaxed) as HWND;
                if !before.is_null() && before != hwnd && GetForegroundWindow() == hwnd {
                    SetForegroundWindow(before);
                }
            } else if message == WM_NCDESTROY {
                RemoveWindowSubclass(hwnd, Some(keep_off), id);
            }
            done
        }
    }

    pub fn watch(wake: fn()) {
        let _ = WAKE.set(wake);
        let spawned = std::thread::Builder::new().name("artosia-displays".into()).spawn(move || {
            let class = wide(CLASS);
            // SAFETY: plain Win32 calls on this thread: register a class, make an invisible
            // top-level window (message-only windows get no broadcasts), pump its messages.
            unsafe {
                let instance = GetModuleHandleW(null());
                let window_class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
                RegisterClassW(&window_class);
                let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), instance, null());
                if hwnd.is_null() {
                    artosia_slides::frame::trace(|| "display watcher: no window".to_string());
                    return;
                }
                artosia_slides::frame::trace(|| "display watcher: listening".to_string());
                // A change can arrive without the message, such as a screen woken from sleep.
                SetTimer(hwnd, 1, if test_mode() { 200 } else { 2000 }, None);
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        });
        if spawned.is_err() {
            artosia_slides::frame::trace(|| "display watcher: no thread".to_string());
        }
    }
}

#[cfg(all(test, windows))]
mod window_tests {
    use super::sys::hide_from_taskbar;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GWL_EXSTYLE, GetWindowLongPtrW, SW_HIDE, SW_SHOWNOACTIVATE, SetWindowLongW, ShowWindow, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };

    #[test]
    fn a_window_that_comes_on_screen_leaves_the_keyboard_where_it_is() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_SHOW};
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: small windows of this thread, made and destroyed here.
        unsafe {
            let make = || CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null());
            let (plain, quiet) = (make(), make());
            hide_from_taskbar(quiet as isize);
            ShowWindow(plain, SW_SHOW);
            // Windows may refuse a test run in the background the keyboard; then there is nothing to hand back.
            let mine = GetForegroundWindow() == plain;
            for _ in 0..2 {
                ShowWindow(quiet, SW_SHOW);
                assert!(!mine || GetActiveWindow() == plain);
                ShowWindow(quiet, SW_HIDE);
            }
            DestroyWindow(quiet);
            DestroyWindow(plain);
        }
    }

    /// winit shows a window and then writes its whole style, taskbar button included.
    #[test]
    fn a_window_stays_off_the_taskbar_when_its_style_is_written_anew() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a small window of this thread, made and destroyed here.
        unsafe {
            let hwnd = CreateWindowExW(WS_EX_APPWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null());
            assert!(!hwnd.is_null());
            hide_from_taskbar(hwnd as isize);
            for _ in 0..2 {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetWindowLongW(hwnd, GWL_EXSTYLE, (WS_EX_APPWINDOW | WS_EX_TOPMOST) as i32);
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
                assert_eq!((style & WS_EX_APPWINDOW, style & WS_EX_TOOLWINDOW), (0, WS_EX_TOOLWINDOW));
                ShowWindow(hwnd, SW_HIDE);
            }
            DestroyWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{Disp, rescan, test_mode};

    /// Looks every two seconds, as Windows does behind its message.
    pub fn watch(wake: fn()) {
        // Where the screens cannot be listed, the start list stands.
        if enumerate().is_none() {
            return;
        }
        let looking = std::thread::Builder::new().name("artosia-displays".into()).spawn(move || {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(if test_mode() { 200 } else { 2000 }));
                rescan("poll", wake);
            }
        });
        if looking.is_err() {
            artosia_slides::frame::trace(|| "display watcher: no thread".to_string());
        }
    }

    pub fn hide_from_taskbar(_hwnd: isize) {}

    /// The screens in the numbers winit gives them (`platform_impl/macos/monitor.rs`): points
    /// times the screen's own scale.
    #[cfg(target_os = "macos")]
    pub fn enumerate() -> Option<Vec<Disp>> {
        use core_graphics::display::CGDisplay;
        let main = CGDisplay::main().id;
        let list: Vec<Disp> = CGDisplay::active_displays()
            .ok()?
            .into_iter()
            .map(|id| {
                let display = CGDisplay::new(id);
                let bounds = display.bounds();
                let mode = display.display_mode();
                let scale = mode.as_ref().map_or(1.0, |mode| mode.pixel_width() as f64 / mode.width().max(1) as f64);
                Disp {
                    name: format!("Monitor #{}", display.model_number()),
                    id: format!("{}-{}-{}", display.vendor_number(), display.model_number(), display.serial_number()),
                    position: ((bounds.origin.x * scale) as i32, (bounds.origin.y * scale) as i32),
                    size: ((bounds.size.width * scale) as u32, (bounds.size.height * scale) as u32),
                    primary: id == main,
                    scale: scale as f32,
                    rate: mode.map_or(0, |mode| mode.refresh_rate().round() as u32),
                }
            })
            .collect();
        (!list.is_empty()).then_some(list)
    }

    /// X11's monitors. Under Wayland with no X11 server there is nothing to ask.
    #[cfg(target_os = "linux")]
    pub fn enumerate() -> Option<Vec<Disp>> {
        use x11rb::connection::Connection;
        use x11rb::protocol::randr::ConnectionExt as _;
        use x11rb::protocol::xproto::ConnectionExt as _;
        if !super::tells_positions() {
            return None;
        }
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let monitors = conn.randr_get_monitors(root, true).ok()?.reply().ok()?.monitors;
        let scale = scale_of(&conn);
        let list: Vec<Disp> = monitors
            .iter()
            .map(|monitor| {
                let name = conn.get_atom_name(monitor.name).ok().and_then(|cookie| cookie.reply().ok()).map(|reply| String::from_utf8_lossy(&reply.name).into_owned()).unwrap_or_default();
                Disp {
                    // An X11 output is a plug on the graphics card, the nearest thing to a monitor's own name here.
                    id: name.clone(),
                    name,
                    position: (i32::from(monitor.x), i32::from(monitor.y)),
                    size: (u32::from(monitor.width), u32::from(monitor.height)),
                    primary: monitor.primary,
                    scale,
                    rate: 0,
                }
            })
            .collect();
        // A desktop may name no first screen; the one at the corner is then it, or the projector would cover both.
        let named = list.iter().any(|disp| disp.primary);
        let list: Vec<Disp> = list.into_iter().map(|disp| Disp { primary: disp.primary || (!named && disp.position == (0, 0)), ..disp }).collect();
        (!list.is_empty()).then_some(list)
    }

    /// The desktop's text scale, which winit takes as every screen's own (`Xft.dpi`).
    #[cfg(target_os = "linux")]
    fn scale_of(conn: &x11rb::rust_connection::RustConnection) -> f32 {
        x11rb::resource_manager::new_from_default(conn).ok().and_then(|base| base.get_value::<f32>("Xft.dpi", "").ok().flatten()).map_or(1.0, |dpi| dpi / 96.0)
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn enumerate() -> Option<Vec<Disp>> {
        None
    }
}

/// Whether the display server tells a program where its windows are and lets it move them.
/// Wayland does neither, by design: its window protocol has no position for a window, so
/// Rune's `WindowHandle::placement` is `None` there for good and `set_position` does nothing.
pub fn tells_positions() -> bool {
    let wayland = ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"].iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    !(cfg!(target_os = "linux") && wayland)
}

/// Takes a window off the taskbar where the system has one; nothing elsewhere.
pub fn hide_from_taskbar(handle: &rune::WindowHandle) {
    let hwnd = handle
        .with_raw_handle(|raw| match raw.as_raw() {
            rune::raw_window_handle::RawWindowHandle::Win32(win) => Some(win.hwnd.get()),
            _ => None,
        })
        .ok()
        .flatten();
    if let Some(hwnd) = hwnd {
        sys::hide_from_taskbar(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disp(name: &str, x: i32, primary: bool) -> Disp {
        Disp { name: name.to_string(), id: format!("monitor {name}"), position: (x, 0), size: (1920, 1080), primary, scale: 1.0, rate: 60 }
    }

    #[test]
    fn one_screen_gives_no_window_until_asked() {
        let list = [disp("A", 0, true)];
        let quiet = plan(&list, &Pins::default());
        assert_eq!(quiet.audience, None);
        assert_eq!(quiet.stage, None);
        assert_eq!(plan(&list, &Pins { here: true, ..Pins::default() }).audience, Some(Spot::Window));
        assert_eq!(plan(&list, &Pins { here: true, off: true, ..Pins::default() }).audience, None);
    }

    #[test]
    fn a_second_screen_takes_the_projector() {
        let list = [disp("A", 0, true), disp("B", 1920, false)];
        let plan = plan(&list, &Pins::default());
        assert_eq!(plan.audience_index, Some(1));
        assert!(matches!(plan.audience, Some(Spot::Screen { number: 2, .. })));
        assert_eq!(super::plan(&list, &Pins { off: true, ..Pins::default() }).audience, None);
    }

    #[test]
    fn a_pinned_stage_has_no_window_when_its_screen_is_gone() {
        let pins = Pins { stage: Some("C".into()), ..Pins::default() };
        let list = [disp("A", 0, true), disp("B", 1920, false), disp("C", 3840, false)];
        assert_eq!(plan(&list, &pins).stage_index, Some(2));
        assert_eq!(plan(&list, &pins).audience_index, Some(1));
        assert_eq!(plan(&list[..2], &pins).stage, None);
        let asked = Pins { stage_window: true, ..pins };
        assert_eq!(plan(&list[..2], &asked).stage, Some(Spot::Window));
    }

    #[test]
    fn a_pinned_projector_is_honoured_while_it_exists() {
        let list = [disp("A", 0, true), disp("B", 1920, false), disp("C", 3840, false)];
        let pins = Pins { audience: Some("C".into()), ..Pins::default() };
        assert_eq!(plan(&list, &pins).audience_index, Some(2));
        assert_eq!(plan(&list[..2], &pins).audience_index, Some(1), "its screen is gone, so the other one");
        // A pin on the first screen, where Artosia's own window is, is passed over.
        let own = Pins { audience: Some("A".into()), ..Pins::default() };
        assert_eq!(plan(&list[..2], &own).audience_index, Some(1));
        assert_eq!(plan(&list[..1], &own).audience, None, "one screen: no projector window");
        assert_eq!(plan(&list[..1], &Pins { here: true, ..own.clone() }).audience, Some(Spot::Window));
        assert_eq!(plan(&list, &Pins { stage: Some("A".into()), ..Pins::default() }).stage, None, "nor the stage view");
        let gone = Pins { audience: Some("Z".into()), ..Pins::default() };
        assert_eq!(plan(&list[..1], &gone).audience, None);
        assert_eq!(plan(&list, &gone).audience_index, Some(1));
    }

    #[test]
    fn a_chosen_monitor_is_found_wherever_it_comes_in_the_list() {
        let all = [disp("A", 0, true), disp("TV", 1920, false), disp("Projector", 3840, false)];
        let picks = || (Some(ScreenPick::Id("monitor Projector".into())), Some(ScreenPick::Id("monitor TV".into())));
        let pins = |list: &[Disp], (audience, stage)| {
            let (audience, stage) = named(list, audience, stage);
            Pins { audience, stage, ..Pins::default() }
        };
        let whole = plan(&all, &pins(&all, picks()));
        assert_eq!((whole.audience_index, whole.stage_index), (Some(2), Some(1)));
        // The stage TV is off this Sunday: the projector keeps the words, and nothing shows the stage view.
        let few = [all[0].clone(), all[2].clone()];
        let less = plan(&few, &pins(&few, picks()));
        assert_eq!((less.audience_index, less.stage_index), (Some(1), None));
        // The same Sunday with settings from before: the numbers were of three screens.
        let old = (Some(ScreenPick::Number(2)), Some(ScreenPick::Number(1)));
        let less = plan(&few, &pins(&few, old.clone()));
        assert_eq!((less.audience_index, less.stage_index), (Some(1), None), "never the band's view for the room");
        let whole = plan(&all, &pins(&all, old));
        assert_eq!((whole.audience_index, whole.stage_index), (Some(2), Some(1)));
    }

    #[test]
    fn the_projector_keeps_a_screen_both_want() {
        let pins = Pins { audience: Some("B".into()), stage: Some("B".into()), ..Pins::default() };
        let list = [disp("A", 0, true), disp("B", 1920, false)];
        let plan = plan(&list, &pins);
        assert_eq!(plan.audience_index, Some(1));
        assert_eq!(plan.stage, None);
    }
}
