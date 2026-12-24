#![cfg_attr(not(test), windows_subsystem = "windows")]
mod ac3;
mod art;
#[cfg(test)]
mod check;
mod dialog;
mod disc;
mod engine;
mod library;
mod paint;
mod subtitles;
mod tags;
mod tray;
mod webm;
use engine::{Command, Engine, Event};
use library::{time, Library};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{DragAcceptFiles, DragFinish, DragQueryFileW},
            WindowsAndMessaging::*,
        },
    },
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
// Windows can deliver painting and size messages synchronously inside
// its own modal move/resize loop, before GetMessage returns to main.
thread_local! {
    static LIVE:std::cell::RefCell<Option<App>>=const{std::cell::RefCell::new(None)};
    static REFRESH:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
}
fn with_window(hwnd: HWND, f: impl FnOnce(&mut App)) {
    LIVE.with(|slot| {
        if let Ok(mut state) = slot.try_borrow_mut() {
            if let Some(app) = state.as_mut().filter(|app| app.hwnd == hwnd) {
                f(app)
            }
        } else {
            // A dialog or fullscreen transition is in progress. Redraw on return.
            REFRESH.set(true);
        }
    });
}
fn dispatch_outer(hwnd: HWND, msg: &MSG) {
    unsafe {
        let handled = msg.hwnd == hwnd
            && LIVE.with_borrow_mut(|slot| slot.as_mut().is_some_and(|a| a.dispatch(msg)));
        if !handled {
            DispatchMessageW(msg);
        }
        if REFRESH.replace(false) {
            with_window(hwnd, |a| a.resize())
        }
    }
}
const FRAME: u32 = WM_APP + 3;
const IMPORT: u32 = WM_APP + 4;
const MEDIA: u32 = WM_APP + 5;
const BAR: i32 = 114;
#[derive(Eq, PartialEq, Copy, Clone, Debug)]
enum Action {
    None,
    Open,
    Folder,
    Tab(bool),
    Search,
    Clear,
    Sort,
    Favorites,
    More,
    Row(usize),
    Fav(usize),
    Seek,
    Volume,
    Mute,
    Play,
    Next,
    Prev,
    Repeat,
    Shuffle,
    Full,
    Stop,
    Scroll,
}
struct Layout {
    w: i32,
    h: i32,
    full: bool,
    hidden: bool,
}
impl Layout {
    fn split(&self) -> i32 {
        if self.full {
            self.w
        } else {
            self.w - (self.w * 33 / 100).clamp(300, 420)
        }
    }
    fn top(&self) -> i32 {
        if self.full {
            0
        } else {
            70
        }
    }
    fn bottom(&self) -> i32 {
        if self.hidden {
            self.h
        } else {
            self.h - BAR
        }
    }
    fn rows(&self) -> usize {
        ((self.bottom() - 207) / 60).max(1) as usize
    }
}
type Batch = (Vec<(PathBuf, tags::Info)>, bool, bool, bool);
struct App {
    hwnd: HWND,
    screen: HWND,
    engine_size: (i32, i32),
    dpi: i32,
    w: i32,
    h: i32,
    full: bool,
    hidden: bool,
    placement: WINDOWPLACEMENT,
    art: art::Cache,
    engine: Engine,
    tray: tray::Tray,
    lib: Library,
    store: library::Store,
    audio: Vec<String>,
    selected: Option<usize>,
    previous_audio: Option<usize>,
    captions: subtitles::Captions,
    show_captions: bool,
    serial: u64,
    loaded: bool,
    on: bool,
    video: bool,
    mute: bool,
    duration: i64,
    position: i64,
    drag_pos: Option<i64>,
    drag: Action,
    hover: Action,
    search: bool,
    scroll: usize,
    error: String,
    busy: bool,
    tx: Sender<Batch>,
    rx: Receiver<Batch>,
    saving: bool,
    suppress_up: bool,
}
impl App {
    fn new(hwnd: HWND, screen: HWND, path: PathBuf) -> Self {
        let (store, lib) = library::Store::open(path);
        let engine = Engine::new(hwnd as usize, screen as usize);
        engine.send(Command::Volume(lib.vol));
        let (tx, rx) = mpsc::channel();
        let (duration, position) = lib
            .current
            .map(|n| (lib.tracks[n].ms, lib.tracks[n].resume))
            .unwrap_or_default();
        let mut result = Self {
            art: art::Cache::new(hwnd as usize),
            hwnd,
            screen,
            engine_size: (0, 0),
            dpi: 96,
            w: 1080,
            h: 710,
            full: false,
            hidden: false,
            placement: WINDOWPLACEMENT::default(),
            engine,
            tray: tray::Tray::new(hwnd),
            lib,
            store,
            audio: Vec::new(),
            selected: None,
            previous_audio: None,
            captions: subtitles::Captions::default(),
            show_captions: true,
            serial: 0,
            loaded: false,
            on: false,
            video: false,
            mute: false,
            duration,
            position,
            drag_pos: None,
            drag: Action::None,
            hover: Action::None,
            search: false,
            scroll: 0,
            error: String::new(),
            busy: false,
            tx,
            rx,
            saving: false,
            suppress_up: false,
        };
        if !result.lib.tracks.is_empty() {
            result.rescan()
        }
        result
    }
    fn rescan(&mut self) {
        self.art.clear();
        let paths = self
            .lib
            .tracks
            .iter()
            .map(|t| t.file.clone())
            .collect::<Vec<_>>();
        let tx = self.tx.clone();
        let hwnd = self.hwnd as usize;
        thread::spawn(move || {
            let all = paths
                .into_iter()
                .map(|p| {
                    let info = tags::metadata(&p);
                    (p, info)
                })
                .collect();
            if tx.send((all, false, false, true)).is_ok() {
                unsafe {
                    PostMessageW(hwnd as _, IMPORT, 0, 0);
                }
            }
        });
    }
    fn choose_order(&mut self) {
        if let Some(k) = unsafe { dialog::order(self.hwnd, self.lib.sort()) } {
            self.lib.order[self.lib.video as usize] = k;
            self.refresh();
            self.reorder_queue();
            self.dirty()
        }
    }
    fn reorder_queue(&mut self) {
        if let Some(i) = self.lib.current {
            if !self.lib.shuffle
                && self.lib.visible.contains(&i)
                && self
                    .lib
                    .queue
                    .iter()
                    .all(|&n| self.lib.tracks[n].video == self.lib.video)
            {
                self.lib.make_queue(i)
            }
        }
    }
    fn px(&self, v: i32) -> i32 {
        (v * self.dpi + 48) / 96
    }
    fn layout(&self) -> Layout {
        Layout {
            w: self.w,
            h: self.h,
            full: self.full,
            hidden: self.hidden,
        }
    }
    fn redraw(&self) {
        if self.tray.active {
            self.tray.refresh();
            return;
        }
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    fn caption_height(&self) -> i32 {
        if self.video && self.show_captions && self.captions.present() {
            if self.full {
                100
            } else {
                78
            }
        } else {
            0
        }
    }
    fn invalidate(&self, left: i32, top: i32, right: i32, bottom: i32) {
        let rect = RECT {
            left: self.px(left),
            top: self.px(top),
            right: self.px(right),
            bottom: self.px(bottom),
        };
        unsafe {
            InvalidateRect(self.hwnd, &rect, 0);
        }
    }
    fn bar(&self) {
        if !self.hidden {
            self.invalidate(0, self.layout().bottom(), self.w + 2, self.h + 2);
        }
    }
    fn progress_pixel(&self, ms: i64) -> i32 {
        if self.duration <= 0 {
            return 0;
        }
        let span = (self.w - 152).max(0);
        (i64::from(span) * ms.clamp(0, self.duration) / self.duration) as i32
    }
    fn update_position(&mut self, ms: i64) {
        let old = std::mem::replace(&mut self.position, ms);
        if old == ms {
            return;
        }
        if self.tray.active {
            if tray::remaining(self.duration, old) != tray::remaining(self.duration, ms) {
                self.tray.refresh();
            }
            return;
        }
        let layout = self.layout();
        let b = layout.bottom();
        let height = self.caption_height();
        if height > 0 && self.captions.at(old) != self.captions.at(ms) {
            self.invalidate(0, b - height, layout.split(), b);
        }
        if self.hidden || self.drag_pos.is_some() {
            return;
        }
        if old / 1000 != ms / 1000 {
            self.invalidate(0, b + 6, 74, b + 41);
        }
        let from = self.progress_pixel(old);
        let to = self.progress_pixel(ms);
        if from != to {
            self.invalidate(68 + from.min(to), b + 16, 85 + from.max(to), b + 32);
        }
    }
    fn fit(&mut self) {
        self.scroll = self
            .scroll
            .min(self.lib.visible.len().saturating_sub(self.layout().rows()))
    }
    fn follow(&mut self) {
        if let Some(k) = self
            .lib
            .visible
            .iter()
            .position(|&x| Some(x) == self.lib.current)
        {
            if k < self.scroll || k >= self.scroll + self.layout().rows() {
                self.scroll = k
            }
        }
        self.fit()
    }
    fn paint_client(&mut self, dc: HDC, clip: RECT) {
        unsafe {
            if IsIconic(self.hwnd) != 0 {
                return;
            }
            let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
            let mut rc = RECT::default();
            if GetClientRect(self.hwnd, &mut rc) == 0 {
                return;
            }
            if self.dpi != dpi
                || self.w != (rc.right * 96 + dpi - 1) / dpi
                || self.h != (rc.bottom * 96 + dpi - 1) / dpi
            {
                self.resize()
            }
            let layout = self.layout();
            if clip.top < self.px(layout.bottom())
                && (!self.video || clip.right > self.px(layout.split()))
            {
                let hero = self
                    .lib
                    .current
                    .filter(|_| !self.video)
                    .map(|i| &self.lib.tracks[i]);
                let list = self
                    .lib
                    .visible
                    .iter()
                    .skip(self.scroll)
                    .take(if self.full { 0 } else { layout.rows() })
                    .map(|&i| &self.lib.tracks[i]);
                self.art.schedule(hero, list);
            }
            paint::draw(self, dc, clip);
        }
    }
    fn resize(&mut self) {
        if self.tray.active {
            self.tray.refresh();
            return;
        }
        unsafe {
            if IsIconic(self.hwnd) != 0 {
                return;
            }
            self.dpi = GetDpiForWindow(self.hwnd).max(96) as _;
            let mut rc = RECT::default();
            GetClientRect(self.hwnd, &mut rc);
            self.w = (rc.right * 96 + self.dpi - 1) / self.dpi;
            self.h = (rc.bottom * 96 + self.dpi - 1) / self.dpi;
            let l = self.layout();
            self.fit();
            let (w, h) = (
                self.px(l.split()),
                self.px(l.bottom() - self.caption_height()) - self.px(l.top()),
            );
            SetWindowPos(
                self.screen,
                null_mut(),
                0,
                self.px(l.top()),
                w,
                h,
                SWP_NOZORDER
                    | SWP_NOACTIVATE
                    | if self.video {
                        SWP_SHOWWINDOW
                    } else {
                        SWP_HIDEWINDOW
                    },
            );
            if self.engine_size != (w, h) {
                self.engine_size = (w, h);
                self.engine.send(Command::Resize(w, h));
            }
            self.redraw();
        }
    }
    fn show_controls(&mut self) {
        if self.tray.active {
            return;
        }
        if self.full {
            if self.hidden {
                self.hidden = false;
                self.resize()
            }
            if self.video && self.on {
                unsafe {
                    SetTimer(self.hwnd, 1, 2400, None);
                }
            }
        }
    }
    fn fullscreen(&mut self) {
        unsafe {
            self.hidden = false;
            if !self.full {
                self.placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as _;
                GetWindowPlacement(self.hwnd, &mut self.placement);
                let mut mon = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as _,
                    ..Default::default()
                };
                GetMonitorInfoW(
                    MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST),
                    &mut mon,
                );
                let r = mon.rcMonitor;
                SetWindowLongW(
                    self.hwnd,
                    GWL_STYLE,
                    (WS_VISIBLE | WS_POPUP | WS_CLIPCHILDREN) as _,
                );
                SetWindowPos(
                    self.hwnd,
                    HWND_TOP,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_FRAMECHANGED,
                );
            } else {
                SetWindowLongW(
                    self.hwnd,
                    GWL_STYLE,
                    (WS_VISIBLE | WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN) as _,
                );
                SetWindowPlacement(self.hwnd, &self.placement);
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
                );
                KillTimer(self.hwnd, 1);
            }
            self.search = false;
            self.full = !self.full;
            self.resize();
            self.show_controls()
        }
    }
    fn remember(&mut self) {
        if let Some(i) = self.lib.current {
            let t = &mut self.lib.tracks[i];
            if t.video {
                t.resume = if self.position > 3000 && self.duration - self.position > 3000 {
                    self.position
                } else {
                    0
                }
            }
        }
    }
    fn save(&mut self) {
        self.remember();
        if self.store.warning.is_none() && self.store.save(&self.lib).is_err() {
            let message = self.store.warning.unwrap_or(
                "Falha ao salvar a biblioteca. Confira o espaço em disco e as permissões da pasta.",
            );
            self.error = message.into();
            if !cfg!(test) {
                unsafe {
                    MessageBoxW(
                        self.hwnd,
                        wide(message).as_ptr(),
                        w!("Pulso"),
                        MB_ICONWARNING,
                    );
                }
            }
        }
        self.saving = false;
        unsafe {
            KillTimer(self.hwnd, 2);
        }
    }
    fn dirty(&mut self) {
        if !self.saving {
            self.saving = true;
            unsafe {
                SetTimer(self.hwnd, 2, 1800, None);
            }
        }
    }
    fn import(&mut self, paths: Vec<PathBuf>, play: bool) {
        if paths.is_empty() {
            return;
        }
        self.busy = true;
        self.redraw();
        let tx = self.tx.clone();
        let h = self.hwnd as usize;
        thread::spawn(move || {
            let playlist = paths.iter().any(|p| {
                p.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("m3u") || ext.eq_ignore_ascii_case("m3u8")
                })
            });
            let files = library::collect(paths)
                .into_iter()
                .map(|p| {
                    let info = tags::metadata(&p);
                    (p, info)
                })
                .collect();
            if tx.send((files, play, playlist, false)).is_ok() {
                unsafe {
                    PostMessageW(h as _, IMPORT, 0, 0);
                }
            }
        });
    }
    fn start(&mut self, i: usize, new_queue: bool, resume: bool) {
        unsafe {
            KillTimer(self.hwnd, 3);
        }
        self.remember();
        self.error.clear();
        self.search = false;
        if new_queue {
            self.lib.make_queue(i)
        } else {
            self.lib.current = Some(i)
        }
        let t = &self.lib.tracks[i];
        self.position = if resume { t.resume } else { 0 };
        self.duration = t.ms;
        self.serial += 1;
        self.video = false;
        self.loaded = true;
        self.on = true;
        self.audio.clear();
        self.previous_audio = None;
        self.selected = None;
        self.captions = if t.video {
            subtitles::Captions::discover(&t.file)
        } else {
            subtitles::Captions::default()
        };
        self.show_captions = true;
        self.engine.send(Command::Load(
            self.serial,
            t.file.clone(),
            self.position,
            None,
            true,
        ));
        self.follow();
        self.hidden = false;
        self.resize();
        self.dirty()
    }
    fn stop(&mut self) {
        unsafe {
            KillTimer(self.hwnd, 3);
        }
        self.engine.send(Command::Stop);
        self.serial += 1;
        self.position = 0;
        self.on = false;
        self.loaded = false;
        self.audio.clear();
        self.previous_audio = None;
        self.selected = None;
        self.captions = subtitles::Captions::default();
        self.video = false;
        self.hidden = false;
        self.resize();
        self.dirty()
    }
    fn step(&mut self, back: bool, auto: bool) {
        if auto {
            self.position = 0;
        }
        if let Some(i) = self.lib.step(back, auto) {
            self.start(i, self.lib.current.is_none(), !auto)
        } else if auto {
            self.stop();
            if self.full {
                self.fullscreen()
            }
        }
    }
    fn events(&mut self) {
        self.engine.acknowledge_wake();
        while let Ok((id, e)) = self.engine.rx.try_recv() {
            if id != self.serial {
                continue;
            }
            match e {
                Event::Audio(labels, n) => {
                    self.audio = labels;
                    self.selected = n;
                }
                Event::Ready(ms, v) => {
                    self.duration = ms;
                    self.video = v;
                    if let Some(i) = self.lib.current {
                        self.lib.tracks[i].ms = ms
                    }
                    self.resize();
                    self.show_controls()
                }
                Event::Time(t) => {
                    self.previous_audio = None;
                    self.update_position(t.min(self.duration.max(0)));
                }
                Event::Playing(p) => {
                    self.on = p;
                    self.show_controls();
                    self.redraw()
                }
                Event::End => self.step(false, true),
                Event::Error(e) => {
                    if let (Some(n), Some(i)) = (self.previous_audio.take(), self.lib.current) {
                        self.serial += 1;
                        self.selected = None;
                        self.engine.send(Command::Load(
                            self.serial,
                            self.lib.tracks[i].file.clone(),
                            self.position,
                            Some(n),
                            self.on,
                        ));
                        if !cfg!(test) {
                            unsafe {
                                MessageBoxW(self.hwnd,w!("Não foi possível abrir a faixa escolhida. Tentando a anterior."),w!("Pulso"),MB_ICONWARNING);
                            }
                        }
                        continue;
                    }
                    self.stop();
                    self.error = format!("Falha no arquivo ou codec. {e}");
                    self.redraw()
                }
            }
        }
    }
    fn seek(&mut self, t: i64) {
        if self.loaded && self.duration > 0 {
            self.update_position(t.clamp(0, self.duration - 1));
            self.engine.send(Command::Seek(self.position));
            self.bar()
        }
    }
    fn volume(&mut self, v: i32) {
        self.lib.vol = v.clamp(0, 100) as u8;
        self.mute = false;
        self.engine.send(Command::Volume(self.lib.vol));
        self.bar();
        self.dirty()
    }
    fn refresh(&mut self) {
        self.lib.filter();
        self.scroll = 0;
        self.redraw()
    }
    fn hit(&self, x: i32, y: i32) -> Action {
        use Action::*;
        let l = self.layout();
        let b = l.bottom();
        let w = l.w;
        if y >= b {
            if y < b + 43 {
                return if (70..=w - 70).contains(&x) {
                    Seek
                } else {
                    None
                };
            }
            if x < 62 {
                return Mute;
            }
            if x <= 170 {
                return Volume;
            }
            for (cx, act) in [
                (w / 2 - 136, Shuffle),
                (w / 2 - 77, Prev),
                (w / 2, Play),
                (w / 2 + 77, Next),
                (w / 2 + 136, Repeat),
                (w - 103, Stop),
                (w - 45, Full),
            ] {
                if (x - cx).abs() <= 28 {
                    return act;
                }
            }
        } else if !self.full {
            if y < 70 {
                if (170..287).contains(&x) {
                    return Tab(false);
                }
                if (291..408).contains(&x) {
                    return Tab(true);
                }
                if (w - 255..w - 152).contains(&x) {
                    return Folder;
                }
                if (w - 142..w - 22).contains(&x) {
                    return Open;
                }
            } else if x > l.split() {
                if y < 125 && x > w - 50 {
                    return More;
                }
                if y < 125 && x > w - 92 {
                    return Favorites;
                }
                if (170..207).contains(&y) && x > w - 155 {
                    return Sort;
                }
                if (130..168).contains(&y) {
                    return if x > w - 54
                        && (!self.lib.query.is_empty() || self.lib.only_album.is_some())
                    {
                        Clear
                    } else {
                        Search
                    };
                }
                if y >= 207 {
                    if x > w - 12 && self.lib.visible.len() > l.rows() {
                        return Scroll;
                    }
                    let n = ((y - 207) / 60) as usize;
                    if n < l.rows() {
                        if let Some(&i) = self.lib.visible.get(n + self.scroll) {
                            return if x > w - 53 { Fav(i) } else { Row(i) };
                        }
                    }
                }
            }
        }
        None
    }
    fn move_drag(&mut self, x: i32, y: i32) {
        match self.drag {
            Action::Volume => self.volume((x - 66) * 100 / 94),
            Action::Seek if self.loaded => {
                let n = (self.w - 152).max(1) as i64;
                self.drag_pos = Some((x - 76).clamp(0, n as i32) as i64 * self.duration / n);
                self.bar()
            }
            Action::Scroll => {
                let l = self.layout();
                let h = (l.bottom() - 212).max(1);
                self.scroll = (y - 207).clamp(0, h) as usize * self.lib.visible.len() / h as usize;
                self.fit();
                self.redraw()
            }
            _ => (),
        }
    }
    fn act(&mut self, act: Action) {
        use Action::*;
        self.search = act == Search;
        match act {
            Open | Folder => {
                if let Ok(paths) = unsafe { dialog::choose(self.hwnd, act == Folder) } {
                    self.import(paths, act == Open)
                }
            }
            Tab(v) => {
                self.lib.video = v;
                self.lib.only_album = Option::None;
                self.lib.query.clear();
                self.lib.fav = false;
                self.refresh();
                self.follow()
            }
            Sort => self.choose_order(),
            Clear => {
                self.lib.only_album = Option::None;
                self.lib.query.clear();
                self.refresh()
            }
            Favorites => {
                self.lib.fav = !self.lib.fav;
                self.refresh()
            }
            More => self.menu(Option::None),
            Row(i) => self.start(i, true, true),
            Fav(i) => {
                self.lib.tracks[i].favorite ^= true;
                self.lib.filter();
                self.fit()
            }
            Mute => {
                self.mute = !self.mute;
                self.engine
                    .send(Command::Volume(if self.mute { 0 } else { self.lib.vol }))
            }
            Play => {
                if self.loaded {
                    self.on = !self.on;
                    self.engine.send(Command::Play(self.on));
                    self.show_controls()
                } else if let Some(i) = self
                    .lib
                    .current
                    .filter(|&i| self.lib.visible.contains(&i))
                    .or_else(|| self.lib.visible.first().copied())
                {
                    self.start(i, true, true)
                } else {
                    self.act(Open)
                }
            }
            Next => self.step(false, false),
            Prev => self.step(true, false),
            Repeat => self.lib.repeat = (self.lib.repeat + 1) % 3,
            Shuffle => {
                self.lib.shuffle ^= true;
                if let Some(i) = self.lib.current {
                    self.lib.make_queue(i)
                }
            }
            Full => self.fullscreen(),
            Stop => self.stop(),
            _ => (),
        }
        if matches!(act, Shuffle | Repeat | Tab(_) | Fav(_)) {
            self.dirty()
        }
        self.redraw()
    }
    fn switch_audio(&mut self, n: usize) {
        if !self.loaded
            || n >= self.audio.len()
            || self.selected.is_none()
            || self.selected == Some(n)
        {
            return;
        }
        let Some(i) = self.lib.current else {
            return;
        };
        self.serial += 1;
        self.previous_audio = self.selected;
        self.selected = None;
        self.engine.send(Command::Load(
            self.serial,
            self.lib.tracks[i].file.clone(),
            self.position,
            Some(n),
            self.on,
        ));
    }
    unsafe fn choose_audio(&mut self) {
        if self.audio.is_empty() {
            MessageBoxW(
                self.hwnd,
                w!("Nenhuma faixa de áudio disponível."),
                w!("Pulso"),
                MB_ICONINFORMATION,
            );
        } else if let Some(n) = dialog::audio(self.hwnd, &self.audio, self.selected) {
            self.switch_audio(n);
        }
    }
    unsafe fn subtitle(&mut self, open: bool) {
        if !self.video {
            MessageBoxW(
                self.hwnd,
                w!("Abra um vídeo para usar legendas."),
                w!("Pulso"),
                MB_ICONINFORMATION,
            );
            return;
        }
        if open || !self.captions.present() {
            let Some(path) = dialog::subtitle(self.hwnd) else {
                return;
            };
            let Some(captions) = subtitles::Captions::load(&path) else {
                MessageBoxW(
                    self.hwnd,
                    w!("Verifique se a legenda está em SRT ou WebVTT, UTF-8, com até 4 MiB."),
                    w!("Pulso"),
                    MB_ICONWARNING,
                );
                return;
            };
            self.captions = captions;
            self.show_captions = true;
        } else {
            self.show_captions = !self.show_captions;
        }
        self.resize();
    }
    fn menu(&mut self, row: Option<usize>) {
        unsafe {
            match (dialog::menu(self.hwnd, row.is_some()), row) {
                (1, Some(i)) => self.act(Action::Row(i)),
                (2, Some(i)) => self.act(Action::Fav(i)),
                (3, Some(i)) => {
                    if self.lib.current == Some(i) {
                        self.stop();
                        self.duration = 0
                    }
                    self.lib.remove(i);
                    self.fit();
                    self.dirty()
                }
                (4, _) => {
                    if let Some(p) = dialog::save(self.hwnd) {
                        if self.lib.export(&p).is_err() {
                            MessageBoxW(
                                self.hwnd,
                                w!("Falha ao salvar a lista."),
                                w!("Pulso"),
                                MB_ICONERROR,
                            );
                        }
                    }
                }
                (6, _) => {
                    if MessageBoxW(self.hwnd,w!("Remover todas as entradas desta categoria, incluindo favoritos? Os arquivos permanecem no disco."),w!("Pulso"),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)!=IDYES{return}
                    let active = self.lib.current.map(|i| self.lib.tracks[i].file.clone());
                    {
                        let cat = self.lib.video;
                        self.lib.tracks.retain(|t| t.video != cat);
                    }
                    self.lib.current = self
                        .lib
                        .tracks
                        .iter()
                        .position(|t| Some(&t.file) == active.as_ref());
                    self.refresh();
                    self.lib.queue.clear();
                    if let Some(i) = self.lib.current {
                        self.lib.make_queue(i);
                        self.follow()
                    } else {
                        self.stop();
                        self.duration = 0
                    }
                    self.dirty()
                }
                (5, _) => self.choose_order(),
                (8, Some(i)) => {
                    self.lib.only_album = Some(self.lib.tracks[i].album().into());
                    self.lib.query.clear();
                    self.lib.fav = false;
                    self.lib.order[self.lib.video as usize] = 5;
                    self.refresh();
                    self.dirty()
                }
                (9, _) => {
                    if let Ok(paths) = dialog::choose(self.hwnd, true) {
                        self.import(paths, true)
                    }
                }
                (10, _) => self.rescan(),
                (11, _) => self.choose_audio(),
                (12, _) => self.subtitle(true),
                (13, _) => self.subtitle(false),
                (7, _) => self.help(),
                _ => (),
            }
            self.redraw()
        }
    }
    fn help(&self) {
        unsafe {
            MessageBoxW(self.hwnd,w!("Minimizar     Enviar à área de notificação\nPasse o mouse sobre o ícone para controlar a música.\nClique no ícone para restaurar a janela.\nA     Faixa de áudio\nCtrl + L     Abrir legenda     ·     L     Mostrar ou ocultar\nEspaço     Reproduzir ou pausar\n← / →     Voltar ou avançar 5 segundos\n↑ / ↓     Volume     ·     M     Mudo\nCtrl + ← / →     Anterior ou próxima\nS     Aleatório     ·     R     Repetição\nF ou F11     Tela cheia     ·     Esc     Voltar\nCtrl + O     Abrir     ·     Ctrl + P     Pasta\nCtrl + F     Buscar     ·     Enter     Primeiro resultado\nBotão direito na faixa     Mais opções\nClique no vídeo     Reproduzir ou pausar\nDuplo clique no vídeo     Tela cheia"),w!("Pulso   ·   Atalhos"),MB_OK);
        }
    }
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    tray::forward(hwnd, msg, wp, lp);
    match msg {
        WM_ERASEBKGND => return 1,
        WM_CLOSE => {
            PostQuitMessage(0);
            return 0;
        }
        WM_SIZE | WM_EXITSIZEMOVE | WM_DISPLAYCHANGE => {
            with_window(hwnd, |a| a.resize());
            return 0;
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            if !dc.is_null() {
                with_window(hwnd, |a| a.paint_client(dc, ps.rcPaint));
            }
            EndPaint(hwnd, &ps);
            return 0;
        }
        WM_PRINTCLIENT => {
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc);
            if wp != 0 {
                with_window(hwnd, |a| a.paint_client(wp as HDC, rc));
            }
            return 0;
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            with_window(hwnd, |a| a.resize());
            return 0;
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(hwnd).max(96) as i32;
            let info = &mut *(lp as *mut MINMAXINFO);
            info.ptMinTrackSize = POINT {
                x: 780 * dpi / 96,
                y: 565 * dpi / 96,
            };
            return 0;
        }
        WM_APPCOMMAND => {
            PostMessageW(hwnd, MEDIA, (lp as usize >> 16) & 0xfff, 0);
            return 1;
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
unsafe extern "system" fn screen_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut ps);
            EndPaint(hwnd, &ps);
            PostMessageW(GetParent(hwnd), FRAME, 0, 0);
            return 0;
        }
        WM_LBUTTONUP => {
            PostMessageW(GetParent(hwnd), MEDIA, 97, 0);
            return 0;
        }
        WM_LBUTTONDBLCLK => {
            PostMessageW(GetParent(hwnd), MEDIA, 99, 0);
            return 0;
        }
        WM_MOUSEMOVE => {
            PostMessageW(GetParent(hwnd), MEDIA, 98, 0);
            return 0;
        }
        WM_LBUTTONDOWN => {
            SetFocus(GetParent(hwnd));
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}
impl App {
    unsafe fn key(&mut self, k: usize) {
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        if ctrl {
            match k {
                76 => self.subtitle(true),
                79 => self.act(Action::Open),
                80 => self.act(Action::Folder),
                70 => self.act(Action::Search),
                37 => self.step(true, false),
                39 => self.step(false, false),
                _ => (),
            }
            return;
        }
        if k == 27 {
            if self.full {
                self.fullscreen()
            } else if self.search || !self.lib.query.is_empty() || self.lib.only_album.is_some() {
                self.lib.only_album = Option::None;
                self.search = false;
                self.lib.query.clear();
                self.refresh()
            }
            return;
        }
        if self.search {
            if k == 8 {
                self.lib.query.pop();
                self.refresh()
            }
            if k == 13 {
                self.search = false;
                if let Some(&i) = self.lib.visible.first() {
                    self.start(i, true, true)
                }
                self.redraw()
            }
            return;
        }
        match k {
            32 | 179 => self.act(Action::Play),
            37 => self.seek(self.position - 5000),
            39 => self.seek(self.position + 5000),
            38 => self.volume(self.lib.vol as i32 + 5),
            40 => self.volume(self.lib.vol as i32 - 5),
            65 => self.choose_audio(),
            76 => self.subtitle(false),
            77 => self.act(Action::Mute),
            70 | 122 => self.act(Action::Full),
            83 => self.act(Action::Shuffle),
            82 => self.act(Action::Repeat),
            176 => self.act(Action::Next),
            177 => self.act(Action::Prev),
            178 => self.act(Action::Stop),
            112 => self.help(),
            _ => (),
        }
    }
    unsafe fn dispatch(&mut self, msg: &MSG) -> bool {
        let wp = msg.wParam;
        let lp = msg.lParam;
        let x = lp as i16 as i32 * 96 / self.dpi;
        let y = (lp >> 16) as i16 as i32 * 96 / self.dpi;
        match msg.message {
            tray::EVENT => self.tray_event(wp, lp),
            WM_TIMER if wp == tray::TIMER => self.tray.tick(),
            FRAME => self.engine.send(Command::Repaint),
            engine::WAKE => self.events(),
            art::READY => {
                if self.art.receive() || self.tray.active {
                    self.redraw()
                } else if !self.full {
                    let l = self.layout();
                    let r = RECT {
                        left: self.px(l.split()),
                        top: self.px(205),
                        right: self.px(self.w),
                        bottom: self.px(l.bottom()),
                    };
                    InvalidateRect(self.hwnd, &r, 0);
                }
            }
            IMPORT => {
                while let Ok((files, play, playlist, scan)) = self.rx.try_recv() {
                    if scan {
                        let mut data: std::collections::HashMap<_, _> = files.into_iter().collect();
                        for t in &mut self.lib.tracks {
                            if let Some(meta) = data.remove(&t.file) {
                                t.info = meta
                            }
                        }
                        self.lib.filter();
                        self.fit();
                        self.reorder_queue();
                        self.redraw();
                        continue;
                    }
                    self.busy = false;
                    self.error.clear();
                    if let Some(i) = self.lib.insert(files) {
                        self.scroll = 0;
                        self.search = false;
                        if play || !self.loaded {
                            if playlist {
                                self.lib.use_imported_queue(i)
                            }
                            self.start(i, !playlist, true)
                        } else if let Some(n) = self.lib.current {
                            self.lib.make_queue(n)
                        }
                        self.dirty();
                    } else {
                        self.error = "Nenhuma mídia compatível encontrada".into()
                    }
                    self.redraw()
                }
            }
            WM_DROPFILES => {
                let drop = wp as *mut _;
                let mut files = vec![];
                for i in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0) {
                    let mut buf = vec![0u16; DragQueryFileW(drop, i, null_mut(), 0) as usize + 1];
                    let n = DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as _) as usize;
                    files.push(PathBuf::from(OsString::from_wide(&buf[..n])));
                }
                DragFinish(drop);
                self.import(files, true)
            }
            MEDIA => match wp {
                11 => self.act(Action::Next),
                12 => self.act(Action::Prev),
                13 => self.act(Action::Stop),
                14 => self.act(Action::Play),
                99 => {
                    KillTimer(self.hwnd, 3);
                    self.suppress_up = true;
                    self.fullscreen()
                }
                98 => self.show_controls(),
                97 => {
                    if !self.suppress_up {
                        SetTimer(self.hwnd, 3, GetDoubleClickTime(), None);
                    }
                    self.suppress_up = false;
                }
                _ => (),
            },
            WM_TIMER if wp == 1 => {
                KillTimer(self.hwnd, 1);
                if self.full && self.on && self.video && self.drag == Action::None {
                    self.hidden = true;
                    self.resize();
                    SetCursor(null_mut());
                }
            }
            WM_TIMER if wp == 3 => {
                KillTimer(self.hwnd, 3);
                if self.video {
                    self.act(Action::Play)
                }
            }
            WM_TIMER if wp == 2 => self.save(),
            WM_MOUSEMOVE => {
                self.show_controls();
                let act = self.hit(x, y);
                if act != self.hover {
                    self.hover = act;
                    self.redraw()
                }
                if act != Action::None {
                    SetCursor(LoadCursorW(
                        null_mut(),
                        if act == Action::Search {
                            IDC_IBEAM
                        } else {
                            IDC_HAND
                        },
                    ));
                }
                self.move_drag(x, y)
            }
            WM_LBUTTONDOWN => {
                SetFocus(self.hwnd);
                let act = self.hit(x, y);
                if matches!(act, Action::Volume | Action::Seek | Action::Scroll) {
                    SetCapture(self.hwnd);
                    self.drag = act;
                    self.move_drag(x, y)
                } else {
                    self.act(act)
                }
            }
            WM_LBUTTONUP => {
                if self.drag != Action::None {
                    self.move_drag(x, y);
                    if let Some(pos) = self.drag_pos.take() {
                        self.seek(pos)
                    }
                    self.drag = Action::None;
                    ReleaseCapture();
                    self.show_controls()
                }
            }
            WM_RBUTTONUP => {
                if let Action::Row(i) | Action::Fav(i) = self.hit(x, y) {
                    self.menu(Some(i))
                }
            }
            WM_MOUSEWHEEL => {
                let d = (wp >> 16) as i16 as i32;
                let mut p = POINT {
                    x: lp as i16 as _,
                    y: (lp >> 16) as i16 as _,
                };
                ScreenToClient(self.hwnd, &mut p);
                if !self.full
                    && p.x >= self.px(self.layout().split())
                    && p.y < self.px(self.h - BAR)
                {
                    self.scroll = (self.scroll as i32 - d.signum() * 3).max(0) as usize;
                    self.fit();
                    self.redraw()
                } else {
                    self.volume(self.lib.vol as i32 + d.signum() * 5)
                }
            }
            WM_KEYDOWN => self.key(wp),
            WM_CHAR if self.search => {
                if let Some(ch) = char::from_u32(wp as u32) {
                    if !ch.is_control() && self.lib.query.len() < 160 {
                        self.lib.query.push(ch);
                        self.refresh()
                    }
                }
            }
            _ => return false,
        }
        true
    }
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(h: HWND, key: u32, data: *const std::ffi::c_void, len: u32) -> i32;
}
unsafe fn create() -> (HWND, HWND) {
    let instance = GetModuleHandleW(null());
    let mut class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(window),
        hInstance: instance,
        hIcon: LoadIconW(instance, 1usize as _),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: w!("Pulso.Main"),
        ..Default::default()
    };
    RegisterClassW(&class);
    class.lpszClassName = w!("Pulso.Screen");
    class.lpfnWndProc = Some(screen_proc);
    class.style = CS_DBLCLKS;
    RegisterClassW(&class);
    let dpi = GetDpiForSystem() as i32;
    let mut work = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
    let width = (1100 * dpi / 96).min(work.right - work.left);
    let height = (756 * dpi / 96).min(work.bottom - work.top);
    let h = CreateWindowExW(
        0,
        w!("Pulso.Main"),
        wide(concat!("Pulso ", env!("CARGO_PKG_VERSION"))).as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        (work.left + work.right - width) / 2,
        (work.top + work.bottom - height) / 2,
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    let dark = 1u32;
    DwmSetWindowAttribute(h, 20, (&dark as *const u32).cast(), 4);
    let color = paint::rgb(0x161a20);
    DwmSetWindowAttribute(h, 35, (&color as *const u32).cast(), 4);
    let child = CreateWindowExW(
        0,
        w!("Pulso.Screen"),
        w!(""),
        WS_CHILD,
        0,
        0,
        640,
        360,
        h,
        null_mut(),
        instance,
        null(),
    );
    DragAcceptFiles(h, 1);
    (h, child)
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return;
        }
        let (hwnd, screen) = create();
        if hwnd.is_null() || screen.is_null() {
            MessageBoxW(
                null_mut(),
                w!("Não foi possível criar a janela."),
                w!("Pulso"),
                MB_ICONERROR,
            );
            return;
        }
        let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
            .join("Pulso")
            .join("biblioteca.dat");
        let mut a = App::new(hwnd, screen, path);
        if let Some(reason) = a.store.warning {
            SetWindowTextW(
                hwnd,
                wide(concat!(
                    "Pulso ",
                    env!("CARGO_PKG_VERSION"),
                    " · Somente leitura"
                ))
                .as_ptr(),
            );
            MessageBoxW(
                hwnd,
                wide(reason).as_ptr(),
                w!("Pulso · Somente leitura"),
                MB_ICONWARNING,
            );
        }
        a.resize();
        a.follow();
        let paths = std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .map(|p| std::path::absolute(&p).unwrap_or(p))
            .collect();
        a.import(paths, true);
        LIVE.with_borrow_mut(|slot| *slot = Some(a));
        ShowWindow(hwnd, SW_SHOWDEFAULT);
        with_window(hwnd, |a| a.resize());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            dispatch_outer(hwnd, &msg);
        }
        let mut a = LIVE
            .with_borrow_mut(Option::take)
            .expect("janela principal");
        a.tray.remove();
        a.save();
        a.engine.send(Command::Quit);
        while !a.engine.finished() {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        a.engine.shutdown();
        DestroyWindow(hwnd);
        CoUninitialize();
    }
}
