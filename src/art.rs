//! One pending decode, 40 small covers and at most one large cover.
use crate::{disc, library::Track, tags};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    ptr::null,
    sync::mpsc::{channel, Receiver, Sender},
};
use windows::{
    core::{Interface, Result, HSTRING},
    Win32::{
        Foundation::{GENERIC_READ, SIZE},
        Graphics::{Gdi::HPALETTE, Imaging::*},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_SCALEUP,
            SIIGBF_THUMBNAILONLY,
        },
    },
};
use windows_sys::Win32::{Graphics::Gdi::DeleteObject, UI::WindowsAndMessaging::PostMessageW};
pub const READY: u32 = 0x8009;
const SMALL: u32 = 80;
const LARGE: u32 = 480;
const LIMIT: usize = 40;
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u8>,
}
unsafe fn scale(
    factory: &IWICImagingFactory,
    source: IWICBitmapSource,
    edge: u32,
) -> Option<Image> {
    let (mut w, mut h) = (0, 0);
    source.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 || w > 12000 || h > 12000 || u64::from(w) * h as u64 > 36_000_000 {
        return None;
    }
    let max = w.max(h);
    if max > edge {
        w = (w * edge / max).max(1);
        h = (h * edge / max).max(1);
    }
    let sc = factory.CreateBitmapScaler().ok()?;
    sc.Initialize(&source, w, h, WICBitmapInterpolationModeLinear)
        .ok()?;
    let output = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGR, &sc).ok()?;
    let mut pixels = vec![0; (w * h * 4) as usize];
    output.CopyPixels(null(), w * 4, &mut pixels).ok()?;
    Some(Image {
        w: w as _,
        h: h as _,
        pixels,
    })
}
unsafe fn embedded(f: &IWICImagingFactory, bytes: &[u8], edge: u32) -> Option<Image> {
    let stream = f.CreateStream().ok()?;
    stream.InitializeFromMemory(bytes).ok()?;
    let decoder = f
        .CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand)
        .ok()?;
    scale(f, decoder.GetFrame(0).ok()?.cast().ok()?, edge)
}
unsafe fn sidecar(f: &IWICImagingFactory, p: &Path, edge: u32) -> Option<Image> {
    let decoder = f
        .CreateDecoderFromFilename(
            &HSTRING::from(p.as_os_str()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )
        .ok()?;
    scale(f, decoder.GetFrame(0).ok()?.cast().ok()?, edge)
}
fn retry<T>(mut read: impl FnMut() -> Option<T>) -> Option<T> {
    for delay in [0, 80, 240, 500] {
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay));
        }
        if let Some(value) = read() {
            return Some(value);
        }
    }
    None
}
unsafe fn thumbnail(f: &IWICImagingFactory, p: &Path, edge: u32) -> Option<Image> {
    if !p.is_file() {
        return None;
    }
    // Recreate the shell item after a transient miss, exclusively on the art worker.
    retry(|| shell_image(f, p, edge))
}
unsafe fn shell_image(f: &IWICImagingFactory, p: &Path, edge: u32) -> Option<Image> {
    let shell: IShellItemImageFactory =
        SHCreateItemFromParsingName(&HSTRING::from(p.as_os_str()), None).ok()?;
    let bitmap = shell
        .GetImage(
            SIZE {
                cx: edge as _,
                cy: edge as _,
            },
            SIIGBF_THUMBNAILONLY | SIIGBF_SCALEUP,
        )
        .ok()?;
    let source = f.CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapIgnoreAlpha);
    DeleteObject(bitmap.0);
    scale(f, source.ok()?.cast().ok()?, edge)
}
unsafe fn load(f: &IWICImagingFactory, path: &Path, large: bool) -> Option<Image> {
    let edge = if large { LARGE } else { SMALL };
    let song = disc::ext(path, "mp3");
    if song {
        if let Some(pic) = tags::picture(path) {
            if let Some(image) = embedded(f, &pic, edge) {
                return Some(image);
            }
        }
    }
    for ext in ["jpg", "png", "jpeg"] {
        let path = path.with_extension(ext);
        if path.is_file() {
            if let Some(image) = sidecar(f, &path, edge) {
                return Some(image);
            }
        }
    }
    let parent = if disc::ext(path, "mpls") {
        path.ancestors().nth(3)?
    } else {
        path.parent()?
    };
    for file in [
        "cover.jpg",
        "folder.jpg",
        "poster.jpg",
        "cover.png",
        "folder.png",
        "poster.png",
    ] {
        let p = parent.join(file);
        if p.is_file() {
            if let Some(image) = sidecar(f, &p, edge) {
                return Some(image);
            }
        }
    }
    if crate::library::kind(path) != Some(true) {
        return None;
    }
    if disc::ext(path, "mpls") {
        return thumbnail(f, &disc::parse(path)?.clips.first()?.file, edge);
    }
    thumbnail(f, path, edge)
}
unsafe fn factory() -> Result<IWICImagingFactory> {
    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
}
type Request = (PathBuf, bool);
type Answer = (Request, Option<Image>);
pub struct Cache {
    tx: Sender<Request>,
    rx: Receiver<Answer>,
    busy: bool,
    items: VecDeque<Answer>,
    hero: Option<Answer>,
}
impl Cache {
    pub fn new(hwnd: usize) -> Self {
        let (tx, work) = channel::<Request>();
        let (done, rx) = channel();
        std::thread::spawn(move || unsafe {
            if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
                return;
            }
            if let Ok(f) = factory() {
                while let Ok(key) = work.recv() {
                    let image = load(&f, &key.0, key.1);
                    if done.send((key, image)).is_err() {
                        break;
                    }
                    if hwnd != 0 {
                        PostMessageW(hwnd as _, READY, 0, 0);
                    }
                }
            }
            CoUninitialize();
        });
        Self {
            tx,
            rx,
            busy: false,
            items: VecDeque::new(),
            hero: None,
        }
    }
    pub fn receive(&mut self) -> bool {
        let mut full = false;
        while let Ok(reply) = self.rx.try_recv() {
            self.busy = false;
            if reply.0 .1 {
                full = true;
                self.hero = Some(reply)
            } else {
                if self.items.len() >= LIMIT {
                    self.items.pop_front();
                }
                self.items.push_back(reply)
            }
        }
        full
    }
    pub fn clear(&mut self) {
        self.items.clear();
        self.hero = None;
    }
    pub fn schedule<'a>(&mut self, main: Option<&Track>, visible: impl Iterator<Item = &'a Track>) {
        if self.busy {
            return;
        }
        if let Some(t) = main {
            if self.hero.as_ref().is_none_or(|((p, _), _)| p != &t.file) {
                self.hero = None;
                self.busy = self.tx.send((t.file.clone(), true)).is_ok();
                return;
            }
        } else {
            self.hero = None
        }
        let mut next = None;
        for t in visible.take(LIMIT) {
            if let Some(pos) = self.items.iter().position(|((path, _), _)| path == &t.file) {
                if let Some(item) = self.items.remove(pos) {
                    self.items.push_back(item)
                }
            } else if next.is_none() {
                next = Some(t)
            }
        }
        if let Some(t) = next {
            self.busy = self.tx.send((t.file.clone(), false)).is_ok()
        }
    }
    pub fn get(&self, t: &Track, large: bool) -> Option<&Image> {
        let item = if large {
            self.hero.as_ref().filter(|((p, _), _)| p == &t.file)
        } else {
            self.items.iter().find(|((p, _), _)| p == &t.file)
        };
        item?.1.as_ref()
    }
}
#[test]
fn transient_thumbnail() {
    let mut attempts = 0;
    assert_eq!(
        retry(|| {
            attempts += 1;
            (attempts == 2).then_some(42)
        }),
        Some(42)
    );
    assert_eq!(attempts, 2);
}
#[test]
#[ignore = "requires PULSO_SAMPLES"]
fn covers() {
    let root = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let f = factory().unwrap();
        let file = root.join("tagged.mp3");
        let tags = tags::metadata(&file);
        assert_eq!(tags.album, "Horizonte");
        assert_eq!(tags.number, 4);
        assert_eq!(tags.artist, "Pulso");
        let im = load(&f, &file, true).expect("embedded artwork");
        assert_eq!(im.w, 480);
        assert!(im.pixels[2] > 190 && im.pixels[1] < 100);
        let small = load(&f, &file, false).unwrap();
        assert_eq!(small.pixels.len(), 80 * 80 * 4);
        let video = load(&f, &root.join("amostra.mp4"), false).expect("video thumbnail");
        assert!(video.pixels.len() <= 80 * 80 * 4 && video.pixels.iter().any(|&x| x > 64));
        drop(f);
        CoUninitialize();
    }
}
#[test]
#[ignore = "requires PULSO_SAMPLES"]
fn bounded_gallery() {
    let f = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap()).join("tagged.mp3");
    let dir = std::path::absolute("target/album-cache-test").unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let mut covers = Cache::new(0);
    let mut lib = crate::library::Library::default();
    let paths: Vec<_> = (0..312).map(|n| dir.join(format!("{n}.mp3"))).collect();
    for path in &paths {
        if !path.exists() {
            std::fs::hard_link(&f, path).unwrap()
        }
    }
    lib.add(paths);
    let now = std::time::Instant::now();
    for batch in lib.tracks.chunks(8) {
        loop {
            covers.receive();
            covers.schedule(batch.first(), batch.iter());
            if !covers.busy {
                break;
            }
            assert!(now.elapsed().as_secs() < 40);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(covers.items.len() <= LIMIT);
    }
    let used: usize = covers
        .items
        .iter()
        .chain(covers.hero.iter())
        .filter_map(|(_, im)| im.as_ref())
        .map(|im| im.pixels.capacity())
        .sum();
    assert_eq!(used, 1_945_600);
    eprintln!(
        "312 tracks, {} cached thumbnails and one full cover, {} bytes",
        covers.items.len(),
        used
    );
}
