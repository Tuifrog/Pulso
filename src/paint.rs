use super::*;
use std::cell::RefCell;
pub const BG: u32 = 0x101317;
const PANEL: u32 = 0x161a20;
const BOX: u32 = 0x22282f;
const EDGE: u32 = 0x2a3038;
const LIGHT: u32 = 0xf2f5f7;
const SUB: u32 = 0xa1acb8;
const DIM: u32 = 0x788593;
const MINT: u32 = 0x72e6c0;
const INK: u32 = 0x0e2721;
pub fn rgb(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | ((c >> 16) & 255)
}
// GDI objects stay on the painting thread. Font sizes and weights are fixed by
// the UI. Keep one small double buffer for clock and playhead updates only.
#[derive(Default)]
struct Resources {
    fonts: Vec<(i32, i32, HFONT)>,
    tile: Option<Buffer>,
}
impl Drop for Resources {
    fn drop(&mut self) {
        for (_, _, font) in self.fonts.drain(..) {
            unsafe {
                DeleteObject(font);
            }
        }
    }
}
thread_local! {static RESOURCES:RefCell<Resources>=RefCell::new(Resources::default());}
unsafe fn ui_font(size: i32, weight: i32) -> HFONT {
    RESOURCES.with_borrow_mut(|r| {
        if let Some(&(_, _, font)) = r.fonts.iter().find(|&&(s, w, _)| s == size && w == weight) {
            return font;
        }
        let name = if weight == 0 {
            w!("Segoe MDL2 Assets")
        } else {
            w!("Segoe UI")
        };
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            if weight == 0 { 400 } else { weight },
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            0,
            0,
            CLEARTYPE_QUALITY as _,
            0,
            name,
        );
        if !font.is_null() {
            r.fonts.push((size, weight, font));
        }
        font
    })
}
struct Buffer {
    dc: HDC,
    bmp: HBITMAP,
    previous: HGDIOBJ,
}
impl Buffer {
    unsafe fn new(dc: HDC, w: i32, h: i32) -> Option<Self> {
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() {
            return None;
        }
        Self::select(mem, CreateCompatibleBitmap(dc, w, h))
    }
    unsafe fn surface(dc: HDC, w: i32, h: i32) -> Option<(Self, *mut u32)> {
        let mem = CreateCompatibleDC(dc);
        if mem.is_null() {
            return None;
        }
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
        let buf = Self::select(mem, bmp)?;
        (!pixels.is_null()).then_some((buf, pixels.cast()))
    }
    unsafe fn select(mem: HDC, bmp: HBITMAP) -> Option<Self> {
        if bmp.is_null() {
            DeleteDC(mem);
            return None;
        }
        let previous = SelectObject(mem, bmp);
        if previous.is_null() {
            DeleteObject(bmp);
            DeleteDC(mem);
            return None;
        }
        Some(Self {
            dc: mem,
            bmp,
            previous,
        })
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
#[derive(Clone, Copy)]
struct Canvas(HDC);
impl Canvas {
    fn rect(self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        unsafe {
            SetDCBrushColor(self.0, rgb(c));
            if r > 0 {
                RoundRect(self.0, x, y, x + w + 1, y + h + 1, 2 * r, 2 * r);
            } else {
                Rectangle(self.0, x, y, x + w + 1, y + h + 1);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn label(
        self,
        x: i32,
        y: i32,
        w: i32,
        text: &str,
        size: i32,
        weight: i32,
        color: u32,
        align: u32,
    ) {
        if w < 1 {
            return;
        }
        let s = wide(text);
        unsafe {
            let old = SelectObject(self.0, ui_font(size, weight));
            SetTextColor(self.0, rgb(color));
            let mut rc = RECT {
                left: x,
                right: x + w,
                top: y - size,
                bottom: y + size,
            };
            DrawTextW(
                self.0,
                s.as_ptr(),
                (s.len() - 1) as i32,
                &mut rc,
                DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | align,
            );
            SelectObject(self.0, old);
        }
    }
    unsafe fn caption(self, width: i32, bottom: i32, height: i32, text: &str) {
        self.rect(0, bottom - height, width, height, 0, 0x060709);
        if text.is_empty() {
            return;
        }
        let s = wide(text);
        let flags = DT_NOPREFIX | DT_CENTER | DT_WORDBREAK;
        SetTextColor(self.0, rgb(0xffffff));
        let max = if height > 80 { 30 } else { 22 };
        for size in (14..=max).rev().step_by(2) {
            let old = SelectObject(self.0, ui_font(size, 600));
            let mut rc = RECT {
                left: 14,
                right: width - 14,
                top: 0,
                bottom: height,
            };
            let used = DrawTextW(self.0, s.as_ptr(), -1, &mut rc, flags | DT_CALCRECT);
            let fits = used <= height - 4 || size == 14;
            if fits {
                rc.left = 14;
                rc.right = width - 14;
                rc.top = bottom - height + (height - used).max(0) / 2;
                rc.bottom = bottom;
                DrawTextW(self.0, s.as_ptr(), -1, &mut rc, flags | DT_END_ELLIPSIS);
            }
            SelectObject(self.0, old);
            if fits {
                break;
            }
        }
    }
    fn icon(self, x: i32, y: i32, code: &str, size: i32, c: u32) {
        self.label(x - size, y, 2 * size, code, size, 0, c, DT_CENTER)
    }
    fn folder(self, x: i32, y: i32, n: i32, fg: u32, bg: u32) {
        let left = x - n / 2;
        let top = y - n * 3 / 8;
        self.rect(left, top, n / 2, n / 3, 2, fg);
        self.rect(left, top + n / 7, n, n * 2 / 3, 2, fg);
        let edge = (n / 12).max(1);
        self.rect(
            left + edge,
            top + n / 7 + edge,
            n - edge * 2,
            n * 2 / 3 - edge * 2,
            1,
            bg,
        );
    }
    fn wave(self, x: i32, y: i32, c: u32) {
        for (i, h) in [8, 16, 26, 15, 8].iter().enumerate() {
            self.rect(x + i as i32 * 6, y - h / 2, 4, *h, 2, c)
        }
    }
    fn cover(self, x: i32, y: i32, w: i32, h: i32, im: &art::Image, crop: bool) {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as _;
        info.bmiHeader.biWidth = im.w;
        info.bmiHeader.biHeight = -im.h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let (mut srcw, mut srch) = (im.w, im.h);
        let (mut dw, mut dh) = (w, h);
        if crop {
            if w * im.h < h * im.w {
                srcw = (im.h * w / h).max(1)
            } else {
                srch = (im.w * h / w).max(1)
            }
        } else if im.w > im.h {
            dh = (im.h * w / im.w).max(1)
        } else {
            dw = (im.w * h / im.h).max(1)
        }
        unsafe {
            SetStretchBltMode(self.0, HALFTONE);
            SetBrushOrgEx(self.0, 0, 0, null_mut());
            StretchDIBits(
                self.0,
                x + (w - dw) / 2,
                y + (h - dh) / 2,
                dw,
                dh,
                (im.w - srcw) / 2,
                (im.h - srch) / 2,
                srcw,
                srch,
                im.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    fn artwork(self, x: i32, y: i32, n: i32, video: bool, seed: usize, compact: bool) {
        const N: i32 = 512;
        thread_local! {static COVER:RefCell<(usize,Vec<u32>)>=const{RefCell::new((usize::MAX,Vec::new()))};}
        let palette = if video { 2 } else { seed % 2 };
        COVER.with_borrow_mut(|(key, pixels)| {
            let variant = palette + 3 * usize::from(compact);
            if *key != variant {
                cover(palette, pixels, compact);
                *key = variant;
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as _;
            info.bmiHeader.biWidth = N;
            info.bmiHeader.biHeight = -N;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            unsafe {
                SetStretchBltMode(self.0, HALFTONE);
                SetBrushOrgEx(self.0, 0, 0, null_mut());
                StretchDIBits(
                    self.0,
                    x,
                    y,
                    n,
                    n,
                    0,
                    0,
                    N,
                    N,
                    pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
        });
    }
}
// A procedurally drawn sleeve. One reusable raster, independent of the library size.
fn cover(palette: usize, pix: &mut Vec<u32>, compact: bool) {
    pix.resize(512 * 512, 0);
    let mut rand = 872345u32;
    let sky = [
        [
            0x124746, 0x81e4c2, 0xffeda8, 0x479e8b, 0x1b6d68, 0x15454a, 0x0e2b34,
        ],
        [
            0x632f49, 0xffae72, 0xffefc3, 0xca6151, 0x973951, 0x592e4a, 0x312739,
        ],
        [
            0x202652, 0x91b8f7, 0xffdba7, 0x646bcc, 0x404592, 0x2c3268, 0x171e43,
        ],
    ][palette];
    for i in 0..512 {
        let x = i as f32 / 512.;
        let ridges = [
            0.49 + 0.073 * (7. * x).sin() + 0.017 * (31. * x).sin() + 0.005 * (97. * x).cos(),
            0.57 + 0.105 * (5.6 * x + 0.8).cos() + 0.018 * (18. * x).sin(),
            0.66 + 0.087 * (6. * x - 1.4).sin() + 0.008 * (41. * x).cos(),
            0.81 + 0.096 * (5. * x + 1.1).sin(),
        ];
        for j in 0..512 {
            let y = j as f32 / 512.;
            let gap = |z: f32| ((z - 0.5).abs() - 0.445).max(0.);
            if !compact && gap(x).powi(2) + gap(y).powi(2) > 0.055f32.powi(2) {
                pix[j * 512 + i] = BG;
                continue;
            }
            rand ^= rand << 13;
            rand ^= rand >> 17;
            rand ^= rand << 5;
            let noise = (rand % 15) as i32 - 7;
            let mut color = 0;
            let (cx, cy, radius) = if compact {
                (0.5, 0.32, 0.135)
            } else {
                (0.60, 0.35, 0.157)
            };
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            let mut base = if d < radius { Some(sky[2]) } else { None };
            if compact {
                if d > 0.16 && (d * 31.).fract() < 0.06 {
                    base = Some(0x79beb0);
                }
            } else if d > 0.19 && d < 0.56 && (d * 47.).fract() < 0.066 {
                base = Some(0xb2dfce)
            }
            if rand.is_multiple_of(2003) && y < 0.42 {
                base = Some(0xffffff)
            }
            for (z, &edge) in ridges.iter().enumerate() {
                if y > edge {
                    base = Some(sky[z + 3])
                }
            }
            for shift in [0, 8, 16] {
                let ch = |v: i32| (v >> shift) & 255;
                let v = base.map(ch).unwrap_or_else(|| {
                    ch(sky[0]) + ((ch(sky[1]) - ch(sky[0])) as f32 * (y * 1.85).min(1.)) as i32
                });
                color |= ((v + noise).clamp(0, 255) as u32) << shift;
            }
            pix[j * 512 + i] = color;
        }
    }
}
// Blend directly into the top-down BGR surface. Alpha runs from 0 to 256.
fn tint(pixel: u32, color: u32, alpha: u32) -> u32 {
    let mix = |mask: u32| (((pixel & mask) * (256 - alpha) + (color & mask) * alpha) >> 8) & mask;
    mix(0xff00ff) | mix(0x00ff00)
}

fn shade_cover(pixels: &mut [u32], side: usize, hot: bool) {
    use tray::{BUTTON_RADIUS, BUTTON_X, BUTTON_Y, WIDTH};
    let scale = side as f32 / WIDTH as f32;
    for (i, row) in pixels.chunks_exact_mut(side).enumerate() {
        let y = (i as f32 + 0.5) / scale;
        // Leave the top of the cover untouched. The fade is strong enough for white sleeves.
        let t = ((y - 91.) / 145.).clamp(0., 1.);
        let fade = (239. * t * t * (3. - 2. * t)) as u32;
        if fade != 0 {
            for pixel in row.iter_mut() {
                *pixel = tint(*pixel, 0x00151c, fade);
            }
        }
        let pill = (y - 27.).abs() < 12.;
        let play = (y - BUTTON_Y as f32).abs() <= BUTTON_RADIUS as f32 + 1.;
        if !pill && !play {
            continue;
        }
        for (j, pixel) in row.iter_mut().enumerate() {
            let x = (j as f32 + 0.5) / scale;
            let (dx, dy, r, color, opacity) = if pill {
                (x - x.clamp(27., 105.), y - 27., 11., 0x02282b, 198.)
            } else {
                (
                    x - BUTTON_X as f32,
                    y - BUTTON_Y as f32,
                    BUTTON_RADIUS as f32,
                    if hot { 0xaff6dc } else { MINT },
                    256.,
                )
            };
            if dx.abs() > r + 1. {
                continue;
            }
            let edge = ((r - (dx * dx + dy * dy).sqrt()) * scale + 0.5).clamp(0., 1.);
            *pixel = tint(*pixel, color, (edge * opacity) as u32);
        }
    }
}

pub unsafe fn compact(a: &App, hwnd: HWND, dc: HDC) {
    use tray::{BUTTON_X, BUTTON_Y, HEIGHT, WIDTH};
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    if r.right <= 0 || r.right != r.bottom {
        return;
    }
    let Some((buf, bits)) = Buffer::surface(dc, r.right, r.bottom) else {
        return;
    };
    let mem = buf.dc;
    SetMapMode(mem, MM_ANISOTROPIC);
    SetWindowExtEx(mem, WIDTH, HEIGHT, null_mut());
    SetViewportExtEx(mem, r.right, r.bottom, null_mut());
    SelectObject(mem, GetStockObject(DC_BRUSH));
    SelectObject(mem, GetStockObject(NULL_PEN));
    SetBkMode(mem, TRANSPARENT as _);
    let c = Canvas(mem);
    let current = a.lib.current.map(|i| &a.lib.tracks[i]);
    if let Some(im) = current.and_then(|t| a.art.get(t, true).or_else(|| a.art.get(t, false))) {
        c.cover(0, 0, WIDTH, HEIGHT, im, true);
    } else {
        c.artwork(
            0,
            0,
            WIDTH,
            current.is_some_and(|t| t.video),
            a.lib.current.unwrap_or(0),
            true,
        );
    }
    // Finish writes by GDI before accessing the bitmap's pixels on the CPU.
    GdiFlush();
    let side = r.right as usize;
    shade_cover(
        std::slice::from_raw_parts_mut(bits, side * side),
        side,
        a.tray.hot,
    );

    let playing = a.loaded && a.on;
    let status = if playing {
        "TOCANDO"
    } else if a.loaded {
        "EM PAUSA"
    } else {
        "PULSO"
    };
    for (i, h) in [5, 9, 12, 7].into_iter().enumerate() {
        c.rect(24 + i as i32 * 4, 33 - h, 2, h, 1, MINT);
    }
    c.label(46, 27, 65, status, 11, 700, 0xffffff, 0);
    let title = current.map_or("Abrir Pulso", |t| t.title());
    let title_size = match title.chars().count() {
        0..=13 => 20,
        14..=18 => 17,
        _ => 15,
    };
    c.label(16, 189, 176, title, title_size, 700, 0xffffff, 0);
    let left = if a.duration > 0 {
        format!(
            "{} restantes",
            time(tray::remaining(a.duration, a.position) * 1000)
        )
    } else if a.loaded {
        "--:-- restantes".into()
    } else {
        "Escolha uma faixa".into()
    };
    c.label(16, 212, 176, &left, 14, 400, 0xf1f7f7, 0);
    if playing {
        for x in [BUTTON_X - 6, BUTTON_X + 2] {
            c.rect(x, BUTTON_Y - 8, 3, 16, 2, 0x003538);
        }
    } else {
        c.icon(BUTTON_X + 1, BUTTON_Y, "\u{e768}", 21, 0x003538);
    }
    let span = WIDTH - 40;
    let progress = if a.duration > 0 {
        (i64::from(span) * a.position.clamp(0, a.duration) / a.duration) as i32
    } else {
        0
    };
    c.rect(18, 234, span + 4, 3, 2, 0x859798);
    c.rect(18, 234, progress + 2, 3, 2, MINT);
    c.rect(16 + progress, 232, 8, 8, 4, MINT);
    SetMapMode(mem, MM_TEXT);
    BitBlt(dc, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
}

#[test]
fn mini_player_contrast() {
    for side in [260, 390, 520] {
        let mut pixels = vec![0xffffff; side * side];
        shade_cover(&mut pixels, side, false);
        let sample = |x: usize, y: usize| pixels[y * side / 260 * side + x * side / 260];
        assert_eq!(sample(130, 80), 0xffffff);
        assert!(sample(20, 180) & 255 < 120);
        assert!(sample(45, 27) & 255 < 110);
        assert_eq!(sample(222, 199), MINT);
    }
}

pub fn draw(a: &App, dc: HDC, clip: RECT) {
    let l = a.layout();
    let lib = &a.lib;
    let h = l.h;
    let w = l.w;
    let b = l.bottom();
    let cw = clip.right - clip.left;
    let ch = clip.bottom - clip.top;
    if cw < 1 || ch < 1 {
        return;
    }
    unsafe {
        let small = cw <= 256 && ch <= 64;
        let buffer = if small {
            RESOURCES
                .with_borrow_mut(|r| r.tile.take())
                .or_else(|| Buffer::new(dc, 256, 64))
        } else {
            Buffer::new(dc, cw, ch)
        };
        let Some(buffer) = buffer else {
            return;
        };
        let mem = buffer.dc;
        SetMapMode(mem, MM_ANISOTROPIC);
        SetWindowExtEx(mem, 96, 96, null_mut());
        SetViewportExtEx(mem, a.dpi, a.dpi, null_mut());
        SetViewportOrgEx(mem, -clip.left, -clip.top, null_mut());
        SelectObject(mem, GetStockObject(DC_BRUSH));
        SelectObject(mem, GetStockObject(NULL_PEN));
        SetBkMode(mem, TRANSPARENT as _);
        let c = Canvas(mem);
        c.rect(0, 0, w + 2, h + 2, 0, BG);
        if clip.top < a.px(b) {
            if !a.full
                && (clip.top < a.px(l.top())
                    || (clip.right > a.px(l.split())
                        && RectVisible(
                            dc,
                            &RECT {
                                left: a.px(l.split()),
                                top: 0,
                                right: a.px(w),
                                bottom: a.px(b),
                            },
                        ) != 0))
            {
                c.rect(0, 0, w, 70, 0, PANEL);
                c.rect(0, 69, w, 1, 0, EDGE);
                c.wave(25, 35, MINT);
                c.label(64, 34, 97, "Pulso", 25, 700, LIGHT, 0);
                c.rect(166, 14, 246, 42, 14, BG);
                for (i, title, ico) in [(0, "Músicas", "\u{e8d6}"), (1, "Vídeos", "\u{e714}")] {
                    let x = 170 + 121 * i;
                    let active = lib.video == (i == 1);
                    let col = if active { MINT } else { SUB };
                    if active || a.hover == Action::Tab(i == 1) {
                        c.rect(x, 18, 117, 34, 11, if active { 0x203b36 } else { BOX })
                    }
                    c.icon(x + 22, 35, ico, 15, col);
                    c.label(x + 40, 34, 75, title, 14, 600, col, 0);
                }
                c.rect(
                    w - 255,
                    16,
                    103,
                    38,
                    10,
                    if a.hover == Action::Folder { EDGE } else { BOX },
                );
                c.folder(
                    w - 233,
                    35,
                    18,
                    LIGHT,
                    if a.hover == Action::Folder { EDGE } else { BOX },
                );
                c.label(w - 214, 34, 60, "Pasta", 14, 600, LIGHT, 0);
                c.rect(
                    w - 142,
                    16,
                    120,
                    38,
                    10,
                    if a.hover == Action::Open {
                        0x97fadd
                    } else {
                        MINT
                    },
                );
                c.icon(w - 119, 35, "\u{e710}", 16, INK);
                c.label(w - 102, 34, 77, "Adicionar", 14, 650, INK, 0);
                let x = l.split();
                let sw = w - x;
                c.rect(x, 70, sw, b - 70, 0, PANEL);
                c.rect(x, 70, 1, b - 70, 0, EDGE);
                c.label(
                    x + 21,
                    102,
                    sw - 120,
                    if lib.fav { "Favoritos" } else { "Biblioteca" },
                    19,
                    650,
                    LIGHT,
                    0,
                );
                c.icon(
                    w - 70,
                    103,
                    if lib.fav { "\u{eb52}" } else { "\u{eb51}" },
                    18,
                    if lib.fav { MINT } else { SUB },
                );
                c.icon(
                    w - 29,
                    103,
                    "\u{e712}",
                    20,
                    if a.hover == Action::More { LIGHT } else { SUB },
                );
                c.rect(
                    x + 16,
                    130,
                    sw - 32,
                    37,
                    10,
                    if a.search { 0x294039 } else { BOX },
                );
                c.icon(x + 36, 149, "\u{e721}", 15, SUB);
                let q = if a.search {
                    format!("{}│", lib.query)
                } else if let Some(album) = &lib.only_album {
                    format!("Álbum · {album}")
                } else if lib.query.is_empty() {
                    "Nome, álbum, artista ou pasta".into()
                } else {
                    lib.query.clone()
                };
                c.label(
                    x + 55,
                    148,
                    sw - 104,
                    &q,
                    13,
                    400,
                    if a.search || !lib.query.is_empty() {
                        LIGHT
                    } else {
                        SUB
                    },
                    0,
                );
                if !lib.query.is_empty() || lib.only_album.is_some() {
                    c.icon(w - 35, 149, "\u{e711}", 13, SUB)
                }
                let count = lib.visible.len();
                let unit = match (lib.video, count) {
                    (true, 1) => "VÍDEO",
                    (true, _) => "VÍDEOS",
                    (_, 1) => "MÚSICA",
                    _ => "MÚSICAS",
                };
                c.label(
                    x + 22,
                    190,
                    sw - 175,
                    &format!("{count}  {unit}"),
                    11,
                    600,
                    DIM,
                    0,
                );
                c.rect(
                    w - 149,
                    176,
                    133,
                    27,
                    9,
                    if a.hover == Action::Sort { EDGE } else { BOX },
                );
                c.icon(w - 132, 190, "\u{e8cb}", 13, MINT);
                c.label(
                    w - 119,
                    189,
                    82,
                    library::ORDER[lib.sort()],
                    12,
                    600,
                    LIGHT,
                    DT_CENTER,
                );
                c.icon(w - 31, 190, "\u{e70d}", 10, SUB);
                if count == 0 {
                    let cy = (b + 206) / 2;
                    c.folder(x + sw / 2, cy - 34, 32, DIM, PANEL);
                    c.label(
                        x,
                        cy + 4,
                        sw,
                        if lib.fav || !lib.query.is_empty() || lib.only_album.is_some() {
                            "Nenhum resultado"
                        } else {
                            "Biblioteca vazia"
                        },
                        15,
                        600,
                        LIGHT,
                        DT_CENTER,
                    );
                    c.label(
                        x,
                        cy + 29,
                        sw,
                        if lib.fav || !lib.query.is_empty() || lib.only_album.is_some() {
                            "Ajuste os filtros de busca"
                        } else {
                            "Arraste arquivos ou pastas aqui"
                        },
                        13,
                        400,
                        SUB,
                        DT_CENTER,
                    );
                }
                for (k, &i) in lib.visible.iter().skip(a.scroll).take(l.rows()).enumerate() {
                    let t = &lib.tracks[i];
                    let y = 207 + 60 * k as i32;
                    let selected = lib.current == Some(i);
                    if selected || matches!(a.hover,Action::Row(n)|Action::Fav(n) if n==i) {
                        c.rect(
                            x + 10,
                            y,
                            sw - 20,
                            56,
                            10,
                            if selected { 0x203632 } else { BOX },
                        )
                    }
                    let accent = if selected { MINT } else { SUB };
                    c.rect(
                        x + 20,
                        y + 10,
                        36,
                        36,
                        8,
                        if selected { 0x2a5046 } else { EDGE },
                    );
                    let extra = if t.video { 20 } else { 0 };
                    if let Some(image) = a.art.get(t, false) {
                        c.cover(x + 20, y + 10, 36 + extra, 36, image, true)
                    } else if selected && a.on {
                        c.wave(x + 24, y + 28, MINT)
                    } else {
                        c.icon(
                            x + 38,
                            y + 28,
                            if t.video { "\u{e714}" } else { "\u{e8d6}" },
                            16,
                            accent,
                        )
                    }
                    c.label(
                        x + 68 + extra,
                        y + 17,
                        sw - 120 - extra,
                        t.title(),
                        14,
                        600,
                        if selected { MINT } else { LIGHT },
                        0,
                    );
                    let tag = if matches!(lib.sort(), 1 | 2) {
                        tags::date(t.info.modified)
                    } else if lib.sort() == 5 && t.info.number != 0 {
                        format!("{:02}", t.info.number)
                    } else if t.ms > 0 {
                        time(t.ms)
                    } else {
                        t.format()
                    };
                    c.label(
                        x + 68 + extra,
                        y + 37,
                        sw - 120 - extra,
                        &format!("{}   ·   {}", tag, t.album()),
                        12,
                        400,
                        SUB,
                        0,
                    );
                    c.icon(
                        w - 33,
                        y + 28,
                        if t.favorite { "\u{eb52}" } else { "\u{eb51}" },
                        15,
                        if t.favorite || a.hover == Action::Fav(i) {
                            MINT
                        } else {
                            DIM
                        },
                    );
                }
                if count > l.rows() {
                    let ht = (b - 212).max(1);
                    let thumb = (ht * l.rows() as i32 / count as i32).max(20);
                    c.rect(
                        w - 6,
                        207 + ((ht - thumb) as usize * a.scroll / (count - l.rows())) as i32,
                        3,
                        thumb,
                        1,
                        DIM,
                    );
                }
            }
            if a.caption_height() > 0
                && clip.left < a.px(l.split())
                && clip.bottom > a.px(b - a.caption_height())
            {
                c.caption(l.split(), b, a.caption_height(), a.captions.at(a.position));
            }
            if !a.video && clip.left < a.px(l.split()) {
                let width = l.split();
                let area = b - l.top();
                let mid = width / 2;
                let n = (area - 138).min(width - 76).clamp(90, 344);
                let y = l.top() + (area - n - 88) / 2;
                let t = lib.current.map(|i| &lib.tracks[i]);
                if let Some(im) = t.and_then(|t| a.art.get(t, true)) {
                    let width = if im.w > im.h {
                        (n * im.w / im.h).min(width - 56)
                    } else {
                        n
                    };
                    c.cover(mid - width / 2, y, width, n, im, false)
                } else {
                    c.artwork(
                        mid - n / 2,
                        y,
                        n,
                        t.map_or(lib.video, |t| t.video),
                        lib.current.unwrap_or(0),
                        false,
                    );
                }
                let title = t.map_or(
                    if lib.video {
                        "Escolha um vídeo"
                    } else {
                        "Escolha uma música"
                    },
                    |t| t.title(),
                );
                c.label(24, y + n + 38, width - 48, title, 24, 650, LIGHT, DT_CENTER);
                let detail = if !a.error.is_empty() {
                    a.error.clone()
                } else if a.busy {
                    "Buscando arquivos…".into()
                } else if a.loaded && a.duration == 0 {
                    "Abrindo mídia…".into()
                } else if let Some(t) = t {
                    format!(
                        "{}    ·    {}",
                        if t.info.artist.is_empty() {
                            t.format()
                        } else {
                            t.info.artist.clone()
                        },
                        t.album()
                    )
                } else {
                    "Adicione uma música, um vídeo ou uma pasta".into()
                };
                c.label(
                    18,
                    y + n + 70,
                    width - 36,
                    &detail,
                    14,
                    400,
                    if a.error.is_empty() { SUB } else { 0xffa395 },
                    DT_CENTER,
                );
            }
        }
        if b < h && clip.bottom > a.px(b) {
            c.rect(0, b, w, h - b, 0, 0x181d23);
            c.rect(0, b, w, 1, 0, EDGE);
            let p = a.drag_pos.unwrap_or(a.position);
            let pos = a.progress_pixel(p);
            if clip.left < a.px(74) && clip.top < a.px(b + 42) {
                c.label(6, b + 24, 66, &time(p), 12, 500, SUB, DT_CENTER);
            }
            if clip.right > a.px(w - 74) && clip.top < a.px(b + 42) {
                c.label(
                    w - 72,
                    b + 24,
                    66,
                    &time(a.duration),
                    12,
                    500,
                    SUB,
                    DT_CENTER,
                );
            }
            if clip.top < a.px(b + 32) && clip.bottom > a.px(b + 16) {
                c.rect(76, b + 22, w - 152, 4, 2, 0x39434b);
                c.rect(76, b + 22, pos, 4, 2, MINT);
                c.rect(71 + pos, b + 19, 10, 10, 5, MINT);
            }
            if clip.bottom > a.px(b + 42) {
                let y = b + 71;
                let mid = w / 2;
                for (x, act, ico, active) in [
                    (mid - 136, Action::Shuffle, "\u{e8b1}", lib.shuffle),
                    (mid - 77, Action::Prev, "\u{e892}", false),
                    (mid + 77, Action::Next, "\u{e893}", false),
                    (
                        mid + 136,
                        Action::Repeat,
                        if lib.repeat == 2 {
                            "\u{e8ed}"
                        } else {
                            "\u{e8ee}"
                        },
                        lib.repeat != 0,
                    ),
                    (
                        w - 45,
                        Action::Full,
                        if a.full { "\u{e73f}" } else { "\u{e740}" },
                        a.full,
                    ),
                    (w - 103, Action::Stop, "\u{e71a}", false),
                    (
                        41,
                        Action::Mute,
                        if a.mute || lib.vol == 0 {
                            "\u{e74f}"
                        } else {
                            "\u{e767}"
                        },
                        false,
                    ),
                ] {
                    if a.hover == act {
                        c.rect(x - 21, y - 21, 42, 42, 21, EDGE)
                    }
                    c.icon(
                        x,
                        y,
                        ico,
                        if matches!(act, Action::Next | Action::Prev) {
                            22
                        } else {
                            18
                        },
                        if active { MINT } else { LIGHT },
                    );
                }
                c.rect(
                    mid - 27,
                    y - 27,
                    54,
                    54,
                    27,
                    if a.hover == Action::Play {
                        0x98fadd
                    } else {
                        MINT
                    },
                );
                c.icon(
                    mid + if a.on { 0 } else { 2 },
                    y,
                    if a.on { "\u{e769}" } else { "\u{e768}" },
                    22,
                    INK,
                );
                let v = if a.mute { 0 } else { lib.vol as i32 };
                c.rect(66, y - 2, 94, 4, 2, 0x3f4951);
                c.rect(66, y - 2, v * 94 / 100, 4, 2, MINT);
                c.rect(62 + v * 94 / 100, y - 4, 8, 8, 4, MINT);
                c.label(169, y, 40, &format!("{v}%"), 12, 500, SUB, 0);
            }
        }
        SetMapMode(mem, MM_TEXT);
        SetViewportOrgEx(mem, 0, 0, null_mut());
        BitBlt(dc, clip.left, clip.top, cw, ch, mem, 0, 0, SRCCOPY);
        if small {
            RESOURCES.with_borrow_mut(|r| r.tile = Some(buffer));
        }
    }
}
