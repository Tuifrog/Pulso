//! Shell notification icon and the non-activating player shown beside it.
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconGetRect, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NIM_SETVERSION, NIN_POPUPOPEN, NIN_SELECT, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
    NOTIFYICON_VERSION_4,
};

pub const WIDTH: i32 = 260;
pub const HEIGHT: i32 = WIDTH;
pub const BUTTON_X: i32 = 222;
pub const BUTTON_Y: i32 = 199;
pub const BUTTON_RADIUS: i32 = 21;
const CORNER: i32 = 13;
const ID: u32 = 1;
const CALLBACK: u32 = WM_APP + 10;
pub const EVENT: u32 = WM_APP + 11;
pub const TIMER: usize = 4;
const MINIMIZE: usize = 1;
const RESTORE: usize = 2;
const TOGGLE: usize = 3;
const RESTART: usize = 4;
const NOTIFY: usize = 5;

pub struct Tray {
    owner: HWND,
    popup: HWND,
    pub active: bool,
    visible: bool,
    anchor: RECT,
    last_inside: Instant,
    pub hot: bool,
}

fn taskbar_created() -> u32 {
    static MSG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

// Defer work out of synchronous window callbacks. ShowWindow can re-enter the window procedure.
pub unsafe fn forward(hwnd: HWND, msg: u32, wp: usize, lp: isize) {
    let action = match msg {
        WM_SIZE if wp == SIZE_MINIMIZED as usize => MINIMIZE,
        CALLBACK => NOTIFY,
        _ if msg >= 0xc000 && msg == taskbar_created() => RESTART,
        _ => return,
    };
    PostMessageW(hwnd, EVENT, action, lp);
}

fn inside(rect: RECT, p: POINT) -> bool {
    p.x >= rect.left && p.x < rect.right && p.y >= rect.top && p.y < rect.bottom
}

fn place(icon: RECT, work: RECT, dpi: i32) -> RECT {
    let px = |x: i32| (x * dpi + 48) / 96;
    let w = px(WIDTH);
    let h = px(HEIGHT);
    let gap = px(5);
    let x = ((icon.left + icon.right - w) / 2).clamp(work.left, (work.right - w).max(work.left));
    let above = icon.top - gap - h;
    let y = if above >= work.top {
        above
    } else {
        icon.bottom + gap
    };
    let y = y.clamp(work.top, (work.bottom - h).max(work.top));
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

fn button(p: POINT, rect: RECT) -> bool {
    let x = p.x * WIDTH / rect.right.max(1) - BUTTON_X;
    let y = p.y * HEIGHT / rect.bottom.max(1) - BUTTON_Y;
    let radius = BUTTON_RADIUS + 2;
    x.abs() <= radius && y.abs() <= radius && x * x + y * y <= radius * radius
}

pub fn remaining(ms: i64, pos: i64) -> i64 {
    (ms - pos).max(0).saturating_add(999) / 1000
}

impl Tray {
    pub fn new(owner: HWND) -> Self {
        taskbar_created();
        Self {
            owner,
            popup: null_mut(),
            active: false,
            visible: false,
            anchor: RECT::default(),
            last_inside: Instant::now(),
            hot: false,
        }
    }
    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.owner,
            uID: ID,
            ..Default::default()
        }
    }
    unsafe fn register(&mut self) -> bool {
        let mut data = self.data();
        data.uCallbackMessage = CALLBACK;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as _);
        if data.hIcon.is_null() {
            data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        let tip = wide("Pulso · Clique para abrir");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
        self.active = true;
        true
    }
    unsafe fn hide(&mut self) {
        if self.visible {
            KillTimer(self.owner, TIMER);
            ShowWindow(self.popup, SW_HIDE);
            self.visible = false;
            self.hot = false;
        }
    }
    pub unsafe fn remove(&mut self) {
        self.hide();
        if self.active {
            Shell_NotifyIconW(NIM_DELETE, &self.data());
            self.active = false;
        }
    }
    pub fn refresh(&self) {
        if self.visible {
            unsafe {
                InvalidateRect(self.popup, null(), 0);
            }
        }
    }
    unsafe fn show(&mut self) {
        self.last_inside = Instant::now();
        if self.visible {
            return;
        }
        if self.popup.is_null() {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(popup_proc),
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                lpszClassName: w!("Pulso.Compact"),
                ..Default::default()
            };
            RegisterClassW(&class);
            self.popup = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                class.lpszClassName,
                w!("Pulso · Reprodução"),
                WS_POPUP,
                0,
                0,
                WIDTH,
                HEIGHT,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if self.popup.is_null() {
                return;
            }
            SetWindowLongPtrW(self.popup, GWLP_USERDATA, self.owner as isize);
        }
        let mut p = POINT::default();
        if GetCursorPos(&mut p) == 0 {
            return;
        }
        let id = NOTIFYICONIDENTIFIER {
            cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.owner,
            uID: ID,
            ..Default::default()
        };
        let mut icon = RECT::default();
        if Shell_NotifyIconGetRect(&id, &mut icon) < 0 || !inside(icon, p) {
            icon = RECT {
                left: p.x - 14,
                top: p.y - 14,
                right: p.x + 15,
                bottom: p.y + 15,
            };
        }
        self.anchor = icon;
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = place(icon, info.rcWork, dx.max(96) as i32);
        let side = r.right - r.left;
        let diameter = 2 * CORNER * side / WIDTH;
        let region = CreateRoundRectRgn(0, 0, side + 1, side + 1, diameter, diameter);
        // The system owns the region if SetWindowRgn succeeds.
        if !region.is_null() && SetWindowRgn(self.popup, region, 0) == 0 {
            DeleteObject(region);
        }
        self.visible = SetWindowPos(
            self.popup,
            HWND_TOPMOST,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        ) != 0;
        if self.visible {
            SetTimer(self.owner, TIMER, 100, None);
            self.refresh();
        }
    }
    pub unsafe fn tick(&mut self) {
        if !self.visible {
            return;
        }
        let mut p = POINT::default();
        let mut r = RECT::default();
        GetWindowRect(self.popup, &mut r);
        if GetCursorPos(&mut p) == 0 {
            self.hide();
            return;
        }
        if inside(r, p) || inside(self.anchor, p) {
            self.last_inside = Instant::now();
        } else if self.last_inside.elapsed() >= Duration::from_millis(500) {
            self.hide();
            return;
        }
        p.x -= r.left;
        p.y -= r.top;
        let hot = button(
            p,
            RECT {
                right: r.right - r.left,
                bottom: r.bottom - r.top,
                ..Default::default()
            },
        );
        if hot != self.hot {
            self.hot = hot;
            self.refresh();
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            self.remove();
            if !self.popup.is_null() {
                DestroyWindow(self.popup);
            }
        }
    }
}

impl App {
    unsafe fn restore_tray(&mut self) {
        self.tray.remove();
        ShowWindow(self.hwnd, SW_RESTORE);
        SetForegroundWindow(self.hwnd);
        self.resize();
        self.show_controls();
    }
    unsafe fn tray_toggle(&mut self) {
        if self.loaded {
            self.act(Action::Play);
        } else if let Some(i) = self
            .lib
            .current
            .or_else(|| self.lib.visible.first().copied())
        {
            self.start(i, true, true);
        } else {
            self.restore_tray();
        }
    }
    pub(super) unsafe fn tray_event(&mut self, action: usize, lp: isize) {
        if action == MINIMIZE {
            if !self.tray.active && IsIconic(self.hwnd) != 0 && self.tray.register() {
                KillTimer(self.hwnd, 1);
                ShowWindow(self.hwnd, SW_HIDE);
            }
            return;
        }
        if !self.tray.active {
            return;
        }
        match action {
            RESTART => {
                self.tray.hide();
                if !self.tray.register() {
                    self.restore_tray();
                }
            }
            RESTORE => self.restore_tray(),
            TOGGLE => self.tray_toggle(),
            NOTIFY => match lp as u16 as u32 {
                WM_MOUSEMOVE | NIN_POPUPOPEN => self.tray.show(),
                WM_LBUTTONUP | NIN_SELECT | 0x401 => self.restore_tray(),
                WM_CONTEXTMENU | WM_RBUTTONUP => {
                    self.tray.hide();
                    let menu = CreatePopupMenu();
                    if menu.is_null() {
                        return;
                    }
                    AppendMenuW(menu, MF_STRING, 1, w!("Abrir Pulso"));
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        2,
                        if self.on {
                            w!("Pausar")
                        } else {
                            w!("Continuar")
                        },
                    );
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(menu, MF_STRING, 3, w!("Sair"));
                    let mut p = POINT::default();
                    GetCursorPos(&mut p);
                    SetForegroundWindow(self.hwnd);
                    let command = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        p.x,
                        p.y,
                        0,
                        self.hwnd,
                        null(),
                    );
                    DestroyMenu(menu);
                    PostMessageW(self.hwnd, WM_NULL, 0, 0);
                    match command {
                        1 => self.restore_tray(),
                        2 => self.tray_toggle(),
                        3 => {
                            PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                        }
                        _ => (),
                    }
                }
                _ => (),
            },
            _ => (),
        }
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let owner = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HWND;
    match msg {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_ERASEBKGND | WM_CLOSE => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            if !dc.is_null() {
                with_window(owner, |a| {
                    let current = a.lib.current.map(|i| &a.lib.tracks[i]);
                    a.art.schedule(current, std::iter::empty());
                    paint::compact(a, hwnd, dc);
                });
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_LBUTTONUP => {
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            let p = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            let action = if button(p, r) { TOGGLE } else { RESTORE };
            PostMessageW(owner, EVENT, action, 0);
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

#[cfg(test)]
unsafe fn capture(app: &App, name: &str) {
    let hwnd = app.tray.popup;
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let (w, h) = (r.right, r.bottom);
    assert_eq!(w, h);
    let region = CreateRectRgn(0, 0, 0, 0);
    assert_ne!(GetWindowRgn(hwnd, region), 0);
    assert_eq!(PtInRegion(region, 0, 0), 0);
    assert_ne!(PtInRegion(region, w / 2, h / 2), 0);
    let screen = GetDC(null_mut());
    let mem = CreateCompatibleDC(screen);
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = 40;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut data = null_mut();
    let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
    assert!(!bitmap.is_null());
    let old = SelectObject(mem, bitmap);
    PatBlt(mem, 0, 0, w, h, BLACKNESS);
    SelectClipRgn(mem, region);
    DeleteObject(region);
    paint::compact(app, hwnd, mem);
    GdiFlush();
    let len = (w * h * 4) as usize;
    let mut file = b"BM".to_vec();
    for n in [
        len as u32 + 54,
        0,
        54,
        40,
        w as u32,
        h as u32,
        0x200001,
        0,
        len as u32,
        0,
        0,
        0,
        0,
    ] {
        file.extend(n.to_le_bytes());
    }
    file.extend_from_slice(std::slice::from_raw_parts(data as *const u8, len));
    std::fs::write(format!("target/{name}.bmp"), file).unwrap();
    SelectObject(mem, old);
    DeleteObject(bitmap);
    DeleteDC(mem);
    ReleaseDC(null_mut(), screen);
}

#[test]
#[ignore = "requires Windows Explorer and PULSO_SAMPLES"]
fn minimize_preview_pause_restore() {
    unsafe {
        let dir = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
        let (h, s) = create();
        let mut app = App::new(h, s, dir.join("tray-test.dat"));
        app.engine.send(Command::Volume(0));
        let first = app
            .lib
            .add(vec![dir.join("Música test.mp3"), dir.join("tagged.mp3")])
            .unwrap();
        app.start(first, true, false);
        LIVE.with_borrow_mut(|slot| *slot = Some(app));
        let pump = |ms: u64| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(ms) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    dispatch_outer(h, &msg);
                }
                thread::sleep(Duration::from_millis(8));
            }
        };
        let wait = |ready: fn(&App) -> bool| {
            let start = Instant::now();
            while !LIVE.with_borrow(|slot| ready(slot.as_ref().unwrap())) {
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "timeout waiting for tray or playback"
                );
                pump(25);
            }
        };
        ShowWindow(h, SW_SHOWNOACTIVATE);
        wait(|a| a.position > 250);
        ShowWindow(h, SW_MINIMIZE);
        wait(|a| a.tray.active);
        assert_eq!(IsWindowVisible(h), 0);
        let notify = |event: u32| {
            PostMessageW(h, CALLBACK, 0, (ID << 16 | event) as isize);
        };
        notify(WM_MOUSEMOVE);
        wait(|a| a.tray.visible);
        let popup = LIVE.with_borrow(|slot| slot.as_ref().unwrap().tray.popup);
        assert_ne!(IsWindowVisible(popup), 0);
        assert_ne!(GetForegroundWindow(), popup);
        let mut r = RECT::default();
        GetClientRect(popup, &mut r);
        let click = |x: i32| {
            let pt = (BUTTON_Y * r.bottom / HEIGHT) << 16 | (x * r.right / WIDTH);
            PostMessageW(popup, WM_LBUTTONUP, 0, pt as isize);
        };
        wait(|a| a.position > 3400);
        with_window(h, |a| capture(a, "compact-playing"));
        click(BUTTON_X);
        wait(|a| !a.on);
        pump(350);
        let paused = LIVE.with_borrow(|slot| slot.as_ref().unwrap().position);
        pump(500);
        with_window(h, |a| {
            assert_eq!(a.position, paused);
            assert!(a.tray.active);
            capture(a, "compact-paused");
        });
        click(BUTTON_X);
        wait(|a| a.on);
        pump(650);
        with_window(h, |a| {
            assert!(a.position > paused);
            a.start(first + 1, true, false);
        });
        notify(NIN_POPUPOPEN);
        wait(|a| {
            a.tray.visible
                && a.position > 100
                && a.art
                    .get(&a.lib.tracks[a.lib.current.unwrap()], true)
                    .is_some()
        });
        with_window(h, |a| capture(a, "compact-cover"));
        click(30);
        wait(|a| !a.tray.active);
        assert_ne!(IsWindowVisible(h), 0);
        assert_eq!(IsIconic(h), 0);
        assert_eq!(IsWindowVisible(popup), 0);
        ShowWindow(h, SW_MINIMIZE);
        wait(|a| a.tray.active);
        notify(NIN_SELECT);
        wait(|a| !a.tray.active);
        assert_ne!(IsWindowVisible(h), 0);
        let mut app = LIVE.with_borrow_mut(Option::take).unwrap();
        app.engine.shutdown();
        drop(app);
        assert_eq!(IsWindow(popup), 0);
        DestroyWindow(h);
    }
}

#[test]
fn geometry_and_countdown() {
    assert_eq!(remaining(120000, 1), 120);
    assert_eq!(remaining(120000, 1000), 119);
    assert_eq!(remaining(120000, 120500), 0);
    let work = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1040,
    };
    for dpi in [96, 144, 192] {
        for y in [0, 1040] {
            let icon = RECT {
                left: -32,
                right: 0,
                top: y,
                bottom: y + 32,
            };
            let r = place(icon, work, dpi);
            assert!(
                r.left >= work.left
                    && r.right <= work.right
                    && r.top >= work.top
                    && r.bottom <= work.bottom
            );
            assert_eq!(r.right - r.left, 260 * dpi / 96);
            assert_eq!(r.bottom - r.top, r.right - r.left);
            let client = RECT {
                right: r.right - r.left,
                bottom: r.bottom - r.top,
                ..Default::default()
            };
            assert!(button(
                POINT {
                    x: BUTTON_X * dpi / 96,
                    y: BUTTON_Y * dpi / 96
                },
                client
            ));
            assert!(!button(POINT { x: 50, y: 50 }, client));
        }
    }
}
