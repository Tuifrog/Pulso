//! A single worker owns all Media Foundation objects. No frames cross into the UI.
use std::{
    path::PathBuf,
    ptr::null,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::*,
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Error, Interface, Result, GUID, HSTRING},
    Win32::{
        Foundation::{E_FAIL, HWND, RECT},
        Media::MediaFoundation::*,
        System::{
            Com::{
                CoInitializeEx, CoUninitialize, StructuredStorage::PROPVARIANT,
                COINIT_MULTITHREADED,
            },
            Variant::VT_I8,
        },
    },
};
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const WAKE: u32 = 0x8001;
pub enum Command {
    Load(u64, PathBuf, i64, Option<usize>, bool),
    Play(bool),
    Seek(i64),
    Volume(u8),
    Resize(i32, i32),
    Repaint,
    Stop,
    Quit,
}
#[derive(Debug)]
pub enum Event {
    Audio(Vec<String>, Option<usize>),
    Ready(i64, bool),
    Playing(bool),
    Time(i64),
    End,
    Error(String),
}
pub struct Engine {
    pub tx: Sender<Command>,
    pub rx: Receiver<(u64, Event)>,
    join: Option<thread::JoinHandle<()>>,
    wake_pending: Arc<AtomicBool>,
}
impl Engine {
    pub fn new(parent: usize, screen: usize) -> Self {
        let (tx, input) = channel();
        let (out, rx) = channel();
        let wake_pending = Arc::new(AtomicBool::new(false));
        let pending = wake_pending.clone();
        let join = thread::spawn(move || unsafe {
            let emit = |id, event| {
                // A single window message drains all queued events, including a burst
                // of Audio, Ready, Playing and Time notifications on startup.
                if out.send((id, event)).is_ok()
                    && parent != 0
                    && !pending.swap(true, Ordering::AcqRel)
                    && PostMessageW(parent as _, WAKE, 0, 0) == 0
                {
                    pending.store(false, Ordering::Release);
                }
            };
            if let Err(e) = CoInitializeEx(None, COINIT_MULTITHREADED).ok() {
                emit(0, Event::Error(e.to_string()));
                return;
            }
            match MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                Ok(()) => {
                    worker(input, screen, &emit);
                    let _ = MFShutdown();
                }
                Err(e) => emit(0, Event::Error(e.to_string())),
            }
            CoUninitialize();
        });
        Self {
            tx,
            rx,
            join: Some(join),
            wake_pending,
        }
    }
    pub fn acknowledge_wake(&self) {
        // Reset before draining so an event arriving during the drain can wake us again.
        self.wake_pending.swap(false, Ordering::AcqRel);
    }
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
    pub fn finished(&self) -> bool {
        self.join.as_ref().is_none_or(|h| h.is_finished())
    }
    pub fn shutdown(&mut self) {
        self.send(Command::Quit);
        if let Some(h) = self.join.take() {
            let _ = h.join();
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

unsafe fn service<T: Interface>(s: &IMFMediaSession, key: &GUID) -> Result<T> {
    let mut ptr = std::ptr::null_mut();
    MFGetService(s, key, &T::IID, &mut ptr)?;
    if ptr.is_null() {
        return Err(E_FAIL.into());
    }
    Ok(T::from_raw(ptr))
}
struct Source(IMFMediaSource);
impl Drop for Source {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Shutdown();
        }
    }
}
struct Session {
    session: IMFMediaSession,
    _src: Source,
    display: Option<IMFVideoDisplayControl>,
    volume: Option<IMFSimpleAudioVolume>,
    clock: Option<IMFPresentationClock>,
    duration: i64,
    video: bool,
    audio: Vec<String>,
    selected: Option<usize>,
    ready: bool,
    playing: bool,
    want: bool,
    pending: bool,
    seek: Option<i64>,
    last: Instant,
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            self.display.take();
            self.volume.take();
            self.clock.take();
            if self.session.Close().is_ok() {
                let t = Instant::now();
                while t.elapsed() < Duration::from_millis(1200) {
                    match self.session.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
                        Ok(e) if e.GetType().ok() == Some(MESessionClosed.0 as u32) => break,
                        Ok(_) => continue,
                        Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => {
                            thread::sleep(Duration::from_millis(3))
                        }
                        _ => break,
                    }
                }
            }
            let _ = self.session.Shutdown();
        }
    }
}
impl Session {
    unsafe fn open(
        file: PathBuf,
        screen: usize,
        offset: i64,
        requested: Option<usize>,
    ) -> Result<Self> {
        let resolver = MFCreateSourceResolver()?;
        let mut obj = None;
        // Keep the extension fast path. If its handler rejects the file, let
        // Media Foundation try other registered handlers (e.g. MKV named .mp4).
        resolver.CreateObjectFromURL(
            &HSTRING::from(file.as_os_str()),
            (MF_RESOLUTION_MEDIASOURCE.0
                | MF_RESOLUTION_CONTENT_DOES_NOT_HAVE_TO_MATCH_EXTENSION_OR_MIME_TYPE.0)
                as u32,
            None,
            &mut MF_OBJECT_TYPE::default(),
            &mut obj,
        )?;
        let src = Source(obj.ok_or(Error::from(E_FAIL))?.cast()?);
        let pd = src.0.CreatePresentationDescriptor()?;
        let duration = (pd.GetUINT64(&MF_PD_DURATION).unwrap_or(0) / 10000) as i64;
        let top = MFCreateTopology()?;
        top.SetUINT32(
            &MF_TOPOLOGY_HARDWARE_MODE,
            MFTOPOLOGY_HWMODE_USE_HARDWARE.0 as u32,
        )?;
        top.SetUINT32(&MF_TOPOLOGY_STATIC_PLAYBACK_OPTIMIZATIONS, 1)?;
        // Inspect unselected descriptors too. The UI keeps an ordinal across Blu-ray clips.
        let mut labels = Vec::new();
        let mut indices = Vec::new();
        let mut default = None;
        for i in 0..pd.GetStreamDescriptorCount()? {
            let mut active = Default::default();
            let mut stream = None;
            pd.GetStreamDescriptorByIndex(i, &mut active, &mut stream)?;
            let Some(sd) = stream else { continue };
            if sd.GetMediaTypeHandler().and_then(|h| h.GetMajorType()).ok()
                != Some(MFMediaType_Audio)
            {
                continue;
            }
            if active.as_bool() && default.is_none() {
                default = Some(indices.len());
            }
            indices.push(i);
            let mut lang = [0u16; 64];
            let mut label = format!("Áudio {}", indices.len());
            if sd.GetString(&MF_SD_LANGUAGE, &mut lang, None).is_ok() {
                let code = String::from_utf16_lossy(
                    &lang[..lang.iter().position(|&c| c == 0).unwrap_or(lang.len())],
                );
                if !code.is_empty() && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    label.push_str(&format!(" · {code}"));
                }
            }
            labels.push(label);
        }
        let chosen = requested
            .filter(|&n| n < indices.len())
            .or(default)
            .or_else(|| (!indices.is_empty()).then_some(0));
        for (n, &i) in indices.iter().enumerate() {
            if Some(n) == chosen {
                pd.SelectStream(i)?;
            } else {
                pd.DeselectStream(i)?;
            }
        }
        let (mut audio, mut video) = (false, false);
        for i in 0..pd.GetStreamDescriptorCount()? {
            let mut selected = Default::default();
            let mut stream = None;
            pd.GetStreamDescriptorByIndex(i, &mut selected, &mut stream)?;
            if !selected.as_bool() {
                continue;
            }
            let sd = stream.ok_or(Error::from(E_FAIL))?;
            let kind = sd.GetMediaTypeHandler()?.GetMajorType()?;

            let activate = if kind == MFMediaType_Audio && !audio {
                audio = true;
                MFCreateAudioRendererActivate()?
            } else if kind == MFMediaType_Video && !video {
                video = true;
                MFCreateVideoRendererActivate(HWND(screen as _))?
            } else {
                pd.DeselectStream(i)?;
                continue;
            };
            let input = MFCreateTopologyNode(MF_TOPOLOGY_SOURCESTREAM_NODE)?;
            input.SetUnknown(&MF_TOPONODE_SOURCE, &src.0)?;
            input.SetUnknown(&MF_TOPONODE_PRESENTATION_DESCRIPTOR, &pd)?;
            input.SetUnknown(&MF_TOPONODE_STREAM_DESCRIPTOR, &sd)?;
            let output = MFCreateTopologyNode(MF_TOPOLOGY_OUTPUT_NODE)?;
            output.SetObject(&activate)?;
            output.SetUINT32(&MF_TOPONODE_STREAMID, 0)?;
            output.SetUINT32(&MF_TOPONODE_NOSHUTDOWN_ON_REMOVE, 0)?;
            top.AddNode(&input)?;
            top.AddNode(&output)?;
            if let Ok(mt) = sd.GetMediaTypeHandler()?.GetCurrentMediaType() {
                if (kind == MFMediaType_Audio && crate::ac3::connect(&top, &input, &output, &mt)?)
                    || crate::webm::connect(&top, &input, &output, &mt)?
                {
                    continue;
                }
            }
            input.ConnectOutput(0, &output, 0)?;
        }
        if !audio && !video {
            return Err(Error::new(
                E_FAIL,
                "Sem faixa de áudio ou vídeo reconhecida",
            ));
        }
        let session = MFCreateMediaSession(None)?;
        if let Err(e) = session.SetTopology(0, &top) {
            let _ = session.Shutdown();
            return Err(e);
        }
        Ok(Self {
            session,
            _src: src,
            display: None,
            volume: None,
            clock: None,
            duration,
            video,
            audio: labels,
            selected: chosen,
            ready: false,
            playing: false,
            want: true,
            pending: false,
            seek: (offset > 0 && offset < duration).then_some(offset),
            last: Instant::now(),
        })
    }
    unsafe fn sync(&mut self) -> Result<()> {
        if !self.ready || self.pending {
            return Ok(());
        }
        if self.seek.is_some() || (self.want && !self.playing) {
            let mut p = PROPVARIANT::default();
            if let Some(ms) = self.seek.take() {
                let v = &mut *p.Anonymous.Anonymous;
                v.vt = VT_I8;
                v.Anonymous.hVal = ms.clamp(0, (self.duration - 1).max(0)) * 10000;
            }
            self.session.Start(&GUID::zeroed(), &p)?;
        } else if !self.want && self.playing {
            self.session.Pause()?;
        } else {
            return Ok(());
        }
        self.pending = true;
        Ok(())
    }
    unsafe fn place(&self, size: (i32, i32)) {
        if let Some(d) = &self.display {
            let _ = d.SetVideoPosition(
                null(),
                &RECT {
                    left: 0,
                    top: 0,
                    right: size.0.max(1),
                    bottom: size.1.max(1),
                },
            );
        }
    }
    unsafe fn gain(&self, vol: u8) {
        if let Some(v) = &self.volume {
            let _ = v.SetMasterVolume((vol.min(100) as f32 / 100.).powi(2));
        }
    }
    unsafe fn poll(&mut self, size: (i32, i32), vol: u8, send: impl Fn(Event)) -> Result<bool> {
        loop {
            let e = match self.session.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
                Ok(e) => e,
                Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => break,
                Err(e) => return Err(e),
            };
            let kind = MF_EVENT_TYPE(e.GetType()? as i32);
            e.GetStatus()?.ok()?;
            if kind == MEError {
                return Err(E_FAIL.into());
            }
            if kind == MESessionTopologyStatus
                && e.GetUINT32(&MF_EVENT_TOPOLOGY_STATUS)? == MF_TOPOSTATUS_READY.0 as u32
            {
                if self.video {
                    self.display = Some(service(&self.session, &MR_VIDEO_RENDER_SERVICE)?);
                    self.place(size);
                }
                self.volume = service(&self.session, &MR_POLICY_VOLUME_SERVICE).ok();
                self.gain(if self.want { vol } else { 0 });
                self.clock = Some(self.session.GetClock()?.cast()?);
                self.ready = true;
                send(Event::Audio(std::mem::take(&mut self.audio), self.selected));
                send(Event::Ready(self.duration, self.video));
            } else if kind == MESessionStarted || kind == MESessionPaused {
                self.pending = false;
                self.playing = kind == MESessionStarted;
                // Seeking a paused session requires a brief Start before Pause.
                if self.playing == self.want {
                    send(Event::Playing(self.playing));
                }
                self.last = Instant::now() - Duration::from_secs(1);
            } else if kind == MESessionEnded {
                return Ok(false);
            }
        }
        self.sync()?;
        if self.ready && !self.pending && self.last.elapsed() >= Duration::from_millis(95) {
            if let Some(c) = &self.clock {
                if let Ok(t) = c.GetTime() {
                    send(Event::Time(t.max(0) / 10000))
                }
            }
            self.last = Instant::now();
        }
        Ok(true)
    }
}
unsafe fn worker(input: Receiver<Command>, screen: usize, emit: &dyn Fn(u64, Event)) {
    let mut current: Option<Session> = None;
    let mut movie: Option<crate::disc::Movie> = None;
    let mut segment = 0usize;
    let mut audio = None;
    let (mut id, mut size, mut volume) = (0, (640, 360), 65);
    loop {
        let wait = match &current {
            None => None,
            Some(s) if !s.ready || s.pending => Some(15),
            Some(s) if s.playing => Some(95),
            Some(_) => None,
        };
        let msg = match wait {
            None => match input.recv() {
                Ok(x) => Some(x),
                Err(_) => break,
            },
            Some(ms) => match input.recv_timeout(Duration::from_millis(ms)) {
                Ok(x) => Some(x),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => break,
            },
        };
        match msg {
            Some(Command::Quit) => break,
            Some(Command::Stop) => {
                current.take();
                movie = None;
            }
            Some(Command::Load(n, p, offset, requested, play)) => {
                audio = requested;
                current.take();
                id = n;
                movie = None;
                let (p, offset) = if crate::disc::ext(&p, "mpls") {
                    let Some(m) = crate::disc::parse(&p) else {
                        emit(
                            id,
                            Event::Error("Playlist Blu-ray inválida ou incompleta".into()),
                        );
                        continue;
                    };
                    let (index, local) = m.locate(offset);
                    segment = index;
                    let file = m.clips[index].file.clone();
                    movie = Some(m);
                    (file, local)
                } else {
                    (p, offset)
                };
                match Session::open(p, screen, offset, audio) {
                    Ok(mut s) => {
                        s.want = play;
                        if !play && s.seek.is_none() {
                            s.seek = Some(0);
                        }
                        current = Some(s);
                    }
                    Err(e) => emit(id, Event::Error(e.to_string())),
                }
            }
            Some(Command::Resize(w, h)) => {
                size = (w, h);
                if let Some(s) = &current {
                    s.place(size)
                }
            }
            Some(Command::Volume(v)) => {
                volume = v;
                if let Some(s) = &current {
                    s.gain(if s.want { v } else { 0 })
                }
            }
            Some(Command::Play(v)) => {
                if let Some(s) = &mut current {
                    s.want = v;
                    s.gain(if v { volume } else { 0 });
                }
            }
            Some(Command::Seek(ms)) => {
                if let Some(s) = &mut current {
                    if let Some(m) = &movie {
                        let (index, local) = m.locate(ms);
                        if index == segment {
                            s.seek = Some(local)
                        } else {
                            let want = s.want;
                            current.take();
                            segment = index;
                            match Session::open(m.clips[index].file.clone(), screen, local, audio) {
                                Ok(mut new) => {
                                    new.want = want;
                                    current = Some(new)
                                }
                                Err(e) => emit(id, Event::Error(e.to_string())),
                            }
                        }
                    } else {
                        s.seek = Some(ms)
                    }
                }
            }
            Some(Command::Repaint) => {
                if let Some(d) = current.as_ref().and_then(|s| s.display.as_ref()) {
                    let _ = d.RepaintVideo();
                }
            }
            None => (),
        }
        if let Some(s) = &mut current {
            let mut cut = false;
            let result = s.poll(size, volume, |e| {
                if let Some(m) = &movie {
                    let c = &m.clips[segment];
                    match e {
                        Event::Ready(_, v) => emit(id, Event::Ready(m.duration, v)),
                        Event::Time(t) => {
                            emit(id, Event::Time(c.offset + (t - c.start).clamp(0, c.length)))
                        }
                        _ => emit(id, e),
                    }
                } else {
                    emit(id, e)
                }
            });
            if let Some(m) = &movie {
                let c = &m.clips[segment];
                if s.playing && !s.pending && c.start + c.length < s.duration - 50 {
                    cut = s
                        .clock
                        .as_ref()
                        .and_then(|clock| clock.GetTime().ok())
                        .is_some_and(|t| t / 10000 >= c.start + c.length)
                }
            }
            match result {
                Ok(true) if !cut => (),
                Ok(_) => {
                    current.take();
                    if let Some(next) = movie.as_ref().and_then(|m| m.clips.get(segment + 1)) {
                        segment += 1;
                        match Session::open(next.file.clone(), screen, next.start, audio) {
                            Ok(new) => current = Some(new),
                            Err(e) => emit(id, Event::Error(e.to_string())),
                        }
                    } else {
                        movie = None;
                        emit(id, Event::End)
                    }
                }
                Err(e) => {
                    emit(id, Event::Error(e.to_string()));
                    current.take();
                }
            }
        }
    }
}
