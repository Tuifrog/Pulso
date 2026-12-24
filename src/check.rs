use super::engine::*;
use std::{
    path::PathBuf,
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
use windows_sys::{core::w, Win32::UI::WindowsAndMessaging::*};
#[test]
#[ignore = "provide local samples with PULSO_SAMPLES"]
fn decode_seek_pause_end() {
    let dir = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
    check_playback(
        &dir,
        &[
            ("Música test.mp3", false),
            ("amostra.mp4", true),
            ("semaudio.mp4", true),
        ],
    );
}

#[test]
#[ignore = "requires PULSO_SAMPLES"]
fn mislabeled_video() {
    let samples = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("mismatch-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let cases = [
        ("sample.mkv", "[teste] vídeo 08.mp4"),
        ("sample.ts", "stream.mp4"),
        ("semaudio.mp4", "vídeo.avi"),
        ("sample.avi", "avi.mp4"),
    ];
    for (original, name) in cases {
        std::fs::copy(samples.join(original), dir.join(name)).unwrap();
    }
    check_playback(&dir, &cases.map(|(_, name)| (name, true)));
    for (original, name) in cases {
        assert!(
            std::fs::read(dir.join(name)).unwrap()
                == std::fs::read(samples.join(original)).unwrap()
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires PULSO_SAMPLES"]
fn webm_playback() {
    use crate::webm::{FRAMES, PCM};
    use std::sync::atomic::Ordering::Relaxed;
    let dir = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
    let before = PCM.load(Relaxed);
    for name in ["sample.webm", "vp9opus.webm"] {
        let frames = FRAMES.load(Relaxed);
        check_playback(&dir, &[(name, true)]);
        assert!(
            FRAMES.load(Relaxed) - frames >= 5,
            "no video frames for {name}"
        );
        if name == "sample.webm" {
            assert!(PCM.load(Relaxed) - before >= 48000, "missing Vorbis PCM");
        }
    }
}

fn check_playback(dir: &std::path::Path, cases: &[(&str, bool)]) {
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            w!("STATIC"),
            w!("Pulso test"),
            WS_POPUP,
            0,
            0,
            640,
            360,
            null_mut(),
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        assert!(!hwnd.is_null());
        let mut engine = Engine::new(0, hwnd as usize);
        engine.send(Command::Volume(0));
        for (i, &(name, expect_video)) in cases.iter().enumerate() {
            let id = i as u64 + 1;
            eprintln!("Testing {name}");
            engine.send(Command::Load(id, dir.join(name), 0, None, true));
            let now = Instant::now();
            let mut phase = 0;
            let mut len = 0;
            let mut audio_selected = false;
            let mut at_seek = 0;
            loop {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                assert!(now.elapsed().as_secs() < 12, "timeout, phase {phase}");
                while let Ok((n, e)) = engine.rx.try_recv() {
                    assert_eq!(id, n);
                    eprintln!("{:?} {:?}", now.elapsed(), e);
                    match e {
                        Event::Error(msg) => panic!("{msg}"),
                        Event::Audio(_, chosen) => audio_selected = chosen.is_some(),
                        Event::Ready(ms, video) => {
                            if name.ends_with(".webm") {
                                assert!(audio_selected);
                            }
                            assert_eq!(video, expect_video);
                            assert!(ms >= 2900);
                            len = ms;
                            phase = 1;
                        }
                        Event::Time(t) if phase == 1 && t >= 250 => {
                            engine.send(Command::Play(false));
                            phase = 2;
                        }
                        Event::Playing(false) if phase == 2 => {
                            engine.send(Command::Resize(640, 360));
                            engine.send(Command::Repaint);
                            at_seek =
                                crate::webm::FRAMES.load(std::sync::atomic::Ordering::Relaxed);
                            engine.send(Command::Seek(len - 900));
                            phase = 3;
                        }
                        Event::Time(t) if phase == 3 && t >= len - 1400 => {
                            engine.send(Command::Play(true));
                            phase = 4;
                        }
                        Event::End => {
                            assert_eq!(phase, 4);
                            if name.ends_with(".webm") {
                                assert!(
                                    crate::webm::FRAMES.load(std::sync::atomic::Ordering::Relaxed)
                                        > at_seek,
                                    "missing video after seek"
                                );
                            }
                            phase = 5;
                        }
                        _ => (),
                    }
                }
                if phase == 5 {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        engine.shutdown();
        DestroyWindow(hwnd);
    }
}

#[test]
#[ignore = "offscreen Windows UI test"]
fn window_controls() {
    use super::{create, paint, Action, App};
    use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};
    unsafe {
        let (h, s) = create();
        assert!(!h.is_null() && !s.is_null());
        let mut a = App::new(h, s, PathBuf::from("target/ui-test.dat"));
        a.lib.add(
            [
                "Água de março.mp3",
                "Outra estação.mp3",
                "Meu vídeo.mp4",
                "Uma tarde de sol.mp3",
            ]
            .iter()
            .map(|s| PathBuf::from("Faixas de teste").join(s))
            .collect(),
        );
        a.lib.make_queue(0);
        a.duration = 250000;
        a.position = 87300;
        a.lib.tracks[0].ms = a.duration;
        a.on = true;
        a.act(Action::Fav(0));
        assert_eq!(a.hit(540, 667), Action::Play);
        assert_eq!(a.hit(800, 220), Action::Row(0));
        a.act(Action::Tab(true));
        assert_eq!(a.lib.visible, vec![2]);
        a.act(Action::Tab(false));
        assert_eq!(a.lib.visible.len(), 3);
        let (w, hgt) = (a.w, a.h);
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = 40;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = hgt;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut data = null_mut();
        let bmp = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
        assert!(!bmp.is_null());
        let old = SelectObject(dc, bmp);
        paint::draw(
            &a,
            dc,
            RECT {
                left: 0,
                top: 0,
                right: w,
                bottom: hgt,
            },
        );
        GdiFlush();
        let len = (w * hgt * 4) as usize;
        let mut file = b"BM".to_vec();
        for n in [
            len as u32 + 54,
            0,
            54,
            40,
            w as u32,
            hgt as u32,
            0x200001,
            0,
            len as u32,
            0,
            0,
            0,
            0,
        ] {
            file.extend(n.to_le_bytes())
        }
        file.extend_from_slice(std::slice::from_raw_parts(data as *const u8, len));
        std::fs::write("target/preview.bmp", file).unwrap();
        let dir =
            PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap_or_else(|| "target".into()));
        let media = dir.join(format!("pulso-captions-{}.mp4", std::process::id()));
        let srt = media.with_extension("srt");
        std::fs::write(
            &srt,
            "1\n00:00:01,000 --> 00:00:04,000\nAção & música\nSegunda linha\n",
        )
        .unwrap();
        a.captions = super::subtitles::Captions::discover(&media);
        std::fs::remove_file(srt).unwrap();
        a.video = true;
        assert_eq!(a.caption_height(), 78);
        // Compare a sequence of small updates against a complete redraw.
        a.position = 1100;
        let all = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: hgt,
        };
        let b = a.layout().bottom();
        let snapshot = || {
            GdiFlush();
            std::slice::from_raw_parts(data as *const u8, len).to_vec()
        };
        paint::draw(&a, dc, all);
        for next in [1800, 2500, 1950] {
            let old = a.progress_pixel(a.position);
            let previous = a.position;
            a.update_position(next);
            let new = a.progress_pixel(next);
            paint::draw(
                &a,
                dc,
                RECT {
                    left: 68 + old.min(new),
                    top: b + 16,
                    right: 85 + old.max(new),
                    bottom: b + 32,
                },
            );
            if previous / 1000 != next / 1000 {
                paint::draw(
                    &a,
                    dc,
                    RECT {
                        left: 0,
                        top: b + 6,
                        right: 74,
                        bottom: b + 41,
                    },
                );
            }
            let partial = snapshot();
            paint::draw(&a, dc, all);
            assert!(snapshot() == partial, "partial paint diverged at {next}");
        }
        for full in [false, true] {
            a.full = full;
            a.hidden = full;
            for (position, visible) in [(1000, true), (4000, false)] {
                a.position = position;
                paint::draw(
                    &a,
                    dc,
                    RECT {
                        left: 0,
                        top: 0,
                        right: w,
                        bottom: hgt,
                    },
                );
                GdiFlush();
                let pixels = std::slice::from_raw_parts(data as *const u32, (w * hgt) as usize);
                let bottom = a.layout().bottom();
                let white = (bottom - a.caption_height() + 2..bottom - 2).any(|y| {
                    (10..a.layout().split() - 10).any(|x| {
                        let pixel = pixels[((hgt - 1 - y) * w + x) as usize];
                        pixel & 0x00ffffff == 0x00ffffff
                    })
                });
                assert_eq!(white, visible, "full={full} time={position}");
            }
        }
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        a.engine.shutdown();
        DestroyWindow(h);
    }
}

#[test]
#[ignore = "requires PULSO_SAMPLES"]
fn end_to_end_queue() {
    use super::{create, Action, App};
    unsafe {
        let dir = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
        let (h, s) = create();
        assert!(!h.is_null() && !s.is_null());
        let mut a = App::new(h, s, dir.join("ui-queue.dat"));
        a.lib.vol = 0;
        a.engine.send(Command::Volume(0));
        a.resize();
        a.lib
            .add(vec![dir.join("amostra.mp4"), dir.join("semaudio.mp4")]);
        a.start(0, true, false);
        let now = Instant::now();
        let mut phase = 0;
        while now.elapsed().as_secs() < 15 {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.hwnd != h || !a.dispatch(&msg) {
                    DispatchMessageW(&msg);
                }
            }
            assert!(a.error.is_empty(), "{}", a.error);
            match phase {
                0 if a.video && a.position > 250 => {
                    assert_ne!(GetWindowLongW(s, GWL_STYLE) as u32 & WS_VISIBLE, 0);
                    a.act(Action::Play);
                    phase = 1
                }
                1 if !a.on && now.elapsed().as_millis() > 1500 => {
                    a.seek(a.duration - 700);
                    a.act(Action::Play);
                    phase = 2
                }
                2 if a.lib.current == Some(1) && a.video && a.position > 200 => {
                    a.seek(a.duration - 600);
                    phase = 3
                }
                3 if !a.loaded => {
                    assert!(!a.on && !a.video);
                    assert_eq!(a.position, 0);
                    phase = 4;
                    break;
                }
                _ => (),
            }
            thread::sleep(Duration::from_millis(8));
        }
        a.engine.shutdown();
        DestroyWindow(h);
        assert_eq!(phase, 4);
    }
}

#[test]
#[ignore = "Windows resize regression"]
fn resize_in_nested_window_loop() {
    use super::{create, paint, App};
    use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::HiDpi::*};
    unsafe {
        let old_dpi = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (hwnd, child) = create();
        assert!(!hwnd.is_null());
        let mut app = App::new(hwnd, child, PathBuf::from("target/test-layout.dat"));
        app.lib.add(
            (0..312)
                .map(|i| PathBuf::from(format!("Teste {i}.mp3")))
                .collect(),
        );
        app.lib.make_queue(0);
        app.duration = 211000;
        app.lib.tracks[0].ms = 211000;
        app.resize();
        let mut initial = RECT::default();
        let mut frame = RECT::default();
        GetClientRect(hwnd, &mut initial);
        GetWindowRect(hwnd, &mut frame);
        let extra_x = frame.right - frame.left - initial.right;
        let extra_y = frame.bottom - frame.top - initial.bottom;
        super::LIVE.with_borrow_mut(|slot| *slot = Some(app));
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, 2560, 1440);
        let old = SelectObject(dc, bmp);
        for (width, height) in [
            (1000, 844),
            (1266, 844),
            (1337, 844),
            (1920, 1080),
            (1210, 766),
            (1552, 952),
        ] {
            assert_ne!(
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    width + extra_x,
                    height + extra_y,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
                ),
                0
            );
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc);
            // The system move/size loop dispatches messages without returning to main().
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            PatBlt(dc, 0, 0, rc.right, rc.bottom, BLACKNESS);
            SendMessageW(hwnd, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
            eprintln!(
                "client {} x {}, DPI {}",
                rc.right,
                rc.bottom,
                GetDpiForWindow(hwnd)
            );
            for (y, color) in [
                (7, 0x161a20),
                (rc.bottom / 2, 0x161a20),
                (rc.bottom - 10, 0x181d23),
            ] {
                assert_eq!(
                    GetPixel(dc, rc.right - 8, y),
                    paint::rgb(color),
                    "last column, width {} y {y}",
                    rc.right
                );
            }
            if width == 1337 {
                let (w, hgt) = (rc.right, rc.bottom);
                let mut info = BITMAPINFO::default();
                info.bmiHeader.biSize = 40;
                info.bmiHeader.biWidth = w;
                info.bmiHeader.biHeight = hgt;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                let mut data = null_mut();
                let shot =
                    CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
                assert!(!shot.is_null());
                let original = SelectObject(dc, shot);
                SendMessageW(hwnd, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
                GdiFlush();
                let len = (w * hgt * 4) as usize;
                let mut file = b"BM".to_vec();
                for n in [
                    len as u32 + 54,
                    0,
                    54,
                    40,
                    w as u32,
                    hgt as u32,
                    0x200001,
                    0,
                    len as u32,
                    0,
                    0,
                    0,
                    0,
                ] {
                    file.extend(n.to_le_bytes())
                }
                file.extend_from_slice(std::slice::from_raw_parts(data as *const u8, len));
                std::fs::write("target/resize.bmp", file).unwrap();
                SelectObject(dc, original);
                DeleteObject(shot);
            }
            super::LIVE.with_borrow(|slot| {
                let a = slot.as_ref().unwrap();
                assert!((a.px(a.w) - rc.right).abs() <= 2);
                assert!((a.px(a.h) - rc.bottom).abs() <= 2);
                assert_eq!(a.hit(a.w - 62, 35), super::Action::Open);
                assert_eq!(a.hit(a.w - 45, a.h - 43), super::Action::Full);
            });
        }
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        let mut app = super::LIVE.with_borrow_mut(Option::take).unwrap();
        app.engine.shutdown();
        DestroyWindow(hwnd);
        SetThreadDpiAwarenessContext(old_dpi);
    }
}

#[test]
fn title_matches_package_version() {
    unsafe {
        let (hwnd, child) = super::create();
        assert!(!hwnd.is_null() && !child.is_null());
        let mut buffer = [0u16; 128];
        let n = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        DestroyWindow(hwnd);
        assert_eq!(
            String::from_utf16_lossy(&buffer[..n as usize]),
            format!("Pulso {}", env!("CARGO_PKG_VERSION"))
        );
    }
}
include!("formats.inc");

#[test]
#[ignore = "requires PULSO_SAMPLES"]
fn audio_formats_and_switch() {
    let dir = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap());
    unsafe {
        let (h, screen) = super::create();
        let mut a = super::App::new(h, screen, dir.join("audio-test.dat"));
        a.engine.send(Command::Volume(0));
        a.resize();
        let pump = |a: &mut super::App, ready: fn(&super::App) -> bool| {
            let now = Instant::now();
            while !ready(a) {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.hwnd != h || !a.dispatch(&msg) {
                        DispatchMessageW(&msg);
                    }
                }
                a.events();
                assert!(a.error.is_empty(), "{}", a.error);
                assert!(
                    now.elapsed().as_secs() < 15,
                    "timeout {:?} at {}",
                    a.lib.current,
                    a.position
                );
                thread::sleep(Duration::from_millis(8));
            }
        };
        for ext in ["wav", "flac", "m4a", "aac", "wma"] {
            eprintln!("audio.{ext}");
            let i = a.lib.add(vec![dir.join(format!("audio.{ext}"))]).unwrap();
            a.start(i, true, false);
            pump(&mut a, |x| x.position > 200);
            assert!(!a.video);
        }
        let i = a.lib.add(vec![dir.join("dual.mp4")]).unwrap();
        a.start(i, true, false);
        pump(&mut a, |x| x.video && x.position > 500);
        assert_eq!(a.audio.len(), 2);
        assert_eq!(a.selected, Some(0));
        a.switch_audio(1);
        pump(&mut a, |x| {
            x.selected == Some(1) && x.position > 1200 && x.previous_audio.is_none()
        });
        a.act(super::Action::Play);
        pump(&mut a, |x| !x.on);
        let pos = a.position;
        a.switch_audio(0);
        pump(&mut a, |x| {
            x.selected == Some(0) && !x.on && x.previous_audio.is_none()
        });
        assert!((pos - a.position).abs() < 500);
        a.engine.shutdown();
        DestroyWindow(h);
    }
}
