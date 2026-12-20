use std::{
    fs::{self, File},
    io::{BufReader, Read, Seek, SeekFrom},
    os::windows::fs::MetadataExt,
    path::Path,
};
#[derive(Clone, Debug, Default)]
pub struct Info {
    pub modified: u64,
    pub album: String,
    pub artist: String,
    pub number: u16,
    pub disc: u16,
}
pub fn metadata(p: &Path) -> Info {
    let mut info = Info {
        modified: fs::metadata(p).map(|m| m.last_write_time()).unwrap_or(0),
        ..Default::default()
    };
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")) {
        scan(p, &mut info, false);
    }
    info
}
pub fn picture(p: &Path) -> Option<Vec<u8>> {
    scan(p, &mut Info::default(), true)
}
fn sync_size(b: &[u8]) -> Option<usize> {
    b.iter().try_fold(0, |n, &x| {
        if x < 128 {
            Some((n << 7) + x as usize)
        } else {
            None
        }
    })
}
fn text(b: &[u8]) -> String {
    if b.len() < 2 {
        return String::new();
    }
    let s = &b[1..];
    let value = match b[0] {
        0 => s.iter().map(|&c| char::from(c)).collect(),
        1 | 2 => {
            let be = b[0] == 2 || s.starts_with(&[254, 255]);
            let u = s
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| {
                    if be {
                        u16::from_be_bytes([p[0], p[1]])
                    } else {
                        u16::from_le_bytes([p[0], p[1]])
                    }
                })
                .collect::<Vec<_>>();
            String::from_utf16_lossy(&u)
        }
        _ => String::from_utf8_lossy(s).into_owned(),
    };
    value
        .trim_start_matches('\u{feff}')
        .split('\0')
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(300)
        .collect()
}
fn extract(mut b: Vec<u8>, v: u8) -> Option<Vec<u8>> {
    let enc = *b.first()?;
    let mut pos = if v == 2 {
        4
    } else {
        b.get(1..)?.iter().position(|&x| x == 0)? + 2
    };
    pos += 1;
    let rest = b.get(pos..)?;
    pos += if enc == 1 || enc == 2 {
        (rest.as_chunks::<2>().0.iter().position(|c| *c == [0, 0])? + 1) * 2
    } else {
        rest.iter().position(|&x| x == 0)? + 1
    };
    if pos >= b.len() {
        return None;
    }
    b.copy_within(pos.., 0);
    b.truncate(b.len() - pos);
    Some(b)
}
// Skip non-text frames by seeking. The cover is read only on demand.
fn scan(p: &Path, info: &mut Info, art: bool) -> Option<Vec<u8>> {
    let mut f = BufReader::new(File::open(p).ok()?);
    let mut head = [0u8; 10];
    f.read_exact(&mut head).ok()?;
    let v = head[3];
    if &head[..3] == b"ID3" && (2..=4).contains(&v) {
        let end = 10 + sync_size(&head[6..10])?.min(32 * 1024 * 1024);
        if head[5] & 0x40 != 0 {
            let mut n = [0; 4];
            f.read_exact(&mut n).ok()?;
            let skip = if v == 4 {
                sync_size(&n)?
            } else {
                u32::from_be_bytes(n) as usize + 4
            };
            if skip + 10 > end {
                return None;
            }
            f.seek(SeekFrom::Start((10 + skip) as u64)).ok()?;
        }
        for _ in 0..1024 {
            let len = if v == 2 { 6 } else { 10 };
            if f.stream_position().ok()? as usize + len > end {
                break;
            }
            let mut h = [0u8; 10];
            if f.read_exact(&mut h[..len]).is_err() || h[0] == 0 {
                break;
            }
            let (key, size) = if v == 2 {
                (&h[..3], u32::from_be_bytes([0, h[3], h[4], h[5]]) as usize)
            } else {
                (
                    &h[..4],
                    if v == 4 {
                        sync_size(&h[4..8])?
                    } else {
                        u32::from_be_bytes(h[4..8].try_into().ok()?) as usize
                    },
                )
            };
            if size == 0 || f.stream_position().ok()? as usize + size > end {
                break;
            }
            let pic = matches!(key, b"APIC" | b"PIC");
            let title = matches!(
                key,
                b"TALB" | b"TAL" | b"TPE1" | b"TP1" | b"TRCK" | b"TRK" | b"TPOS" | b"TPA"
            );
            if !(art && pic && size <= 8 * 1024 * 1024 || !art && title && size <= 4096) {
                f.seek_relative(size as i64).ok()?;
                continue;
            }
            let mut bytes = vec![0; size];
            f.read_exact(&mut bytes).ok()?;
            if head[5] & 128 != 0 || v == 4 && h[9] & 2 != 0 {
                let mut prev = false;
                bytes.retain(|&x| {
                    let keep = !(prev && x == 0);
                    prev = x == 255;
                    keep
                });
            }
            if v == 4 && h[9] & 1 != 0 && bytes.len() >= 4 {
                bytes.drain(0..4);
            }
            if pic {
                return extract(bytes, v);
            }
            let s = text(&bytes);
            let number = || {
                s.split('/')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .parse()
                    .unwrap_or(0)
            };
            match key {
                b"TALB" | b"TAL" => info.album = s,
                b"TPE1" | b"TP1" => info.artist = s,
                b"TRCK" | b"TRK" => info.number = number(),
                _ => info.disc = number(),
            }
        }
    }
    if !art && info.album.is_empty() {
        let mut b = [0; 128];
        if f.seek(SeekFrom::End(-128)).is_ok() && f.read_exact(&mut b).is_ok() && &b[..3] == b"TAG"
        {
            b[62] = 0;
            info.album = text(&b[62..93]);
            if info.number == 0 && b[125] == 0 {
                info.number = b[126] as u16
            }
        }
    }
    None
}
pub fn date(t: u64) -> String {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    #[link(name = "kernel32")]
    extern "system" {
        fn FileTimeToLocalFileTime(t: *const FILETIME, out: *mut FILETIME) -> i32;
        fn FileTimeToSystemTime(t: *const FILETIME, out: *mut SYSTEMTIME) -> i32;
    }
    let f = FILETIME {
        dwLowDateTime: t as u32,
        dwHighDateTime: (t >> 32) as u32,
    };
    let mut local = FILETIME::default();
    let mut when = SYSTEMTIME::default();
    if t != 0
        && unsafe {
            FileTimeToLocalFileTime(&f, &mut local) != 0
                && FileTimeToSystemTime(&local, &mut when) != 0
        }
    {
        format!("{:02}/{:02}/{}", when.wDay, when.wMonth, when.wYear)
    } else {
        "Sem data".into()
    }
}
#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn unicode() {
        assert_eq!(text(&[1, 255, 254, 65, 0, 233, 0, 0, 0]), "Aé");
        assert_eq!(text(&[3, 65, 0]), "A");
        assert!(sync_size(&[128, 0, 0, 0]).is_none());
    }
    #[test]
    fn bounds() {
        assert!(extract(vec![3, 0, 3, 8], 3).is_none());
        assert!(extract(vec![], 2).is_none());
    }
}
