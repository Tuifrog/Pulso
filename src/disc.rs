//! Local, unencrypted Blu-ray movie playlists. One segment open at a time.
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
#[derive(Clone, Debug)]
pub struct Clip {
    pub file: PathBuf,
    pub start: i64,
    pub length: i64,
    pub offset: i64,
}
#[derive(Debug)]
pub struct Movie {
    pub clips: Vec<Clip>,
    pub duration: i64,
}
impl Movie {
    pub fn locate(&self, time: i64) -> (usize, i64) {
        let pos = time.clamp(0, self.duration.saturating_sub(1));
        let i = self
            .clips
            .partition_point(|c| c.offset + c.length <= pos)
            .min(self.clips.len() - 1);
        (i, pos - self.clips[i].offset + self.clips[i].start)
    }
}
pub fn ext(p: &Path, extension: &str) -> bool {
    p.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
}
fn read_limit(path: &Path, n: usize) -> Option<Vec<u8>> {
    let f = fs::File::open(path).ok()?;
    let mut data = Vec::new();
    f.take(n as u64).read_to_end(&mut data).ok()?;
    Some(data)
}
fn short(d: &[u8], i: usize) -> Option<usize> {
    Some(u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?) as usize)
}
fn word(d: &[u8], i: usize) -> Option<usize> {
    Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize)
}
fn origin(root: &Path, name: &str, stc: u8) -> Option<usize> {
    let raw = read_limit(&root.join("CLIPINF").join(format!("{name}.clpi")), 65536)?;
    if !raw.starts_with(b"HDMV") {
        return None;
    }
    let table = word(&raw, 8)?;
    let mut pos = table + 6;
    for _ in 0..*raw.get(table + 5)? {
        let count = *raw.get(pos + 4)?;
        let base = *raw.get(pos + 5)?;
        pos += 6;
        for i in 0..count {
            if base.checked_add(i)? == stc {
                return word(&raw, pos + 6);
            }
            pos += 14;
        }
    }
    None
}
pub fn parse(path: &Path) -> Option<Movie> {
    let root = path.parent()?.parent()?;
    let data = read_limit(path, 2 * 1024 * 1024)?;
    if !data.starts_with(b"MPLS") {
        return None;
    }
    let at = word(&data, 8)?;
    let end = at + 4 + word(&data, at)?;
    if end > data.len() {
        return None;
    }
    let count = short(&data, at + 6)?;
    if count == 0 || count > 2048 {
        return None;
    }
    let mut cur = at + 10;
    let mut duration = 0;
    let mut clips = vec![];
    for _ in 0..count {
        let len = short(&data, cur)?;
        cur += 2;
        if len < 20 || cur + len > end {
            return None;
        }
        let raw = &data[cur..cur + len];
        cur += len;
        if !raw[..5].iter().all(u8::is_ascii_digit) || &raw[5..9] != b"M2TS" {
            return None;
        }
        let id = std::str::from_utf8(&raw[..5]).ok()?;
        let file = root.join("STREAM").join(format!("{id}.m2ts"));
        if !file.is_file() {
            return None;
        }
        let begin = word(raw, 12)?;
        let stop = word(raw, 16)?;
        let length = stop.checked_sub(begin)? as i64 / 45;
        if length == 0 {
            return None;
        }
        let base = origin(root, id, raw[11]).unwrap_or(begin);
        let start = begin.saturating_sub(base) as i64 / 45;
        clips.push(Clip {
            file,
            start,
            length,
            offset: duration,
        });
        duration += length;
    }
    Some(Movie { clips, duration })
}
pub fn main_feature(p: &Path) -> Option<PathBuf> {
    let root = if p.is_dir() {
        if p.join("BDMV").is_dir() {
            p.join("BDMV")
        } else {
            p.into()
        }
    } else {
        p.parent()?.into()
    };
    if !root.join("STREAM").is_dir() {
        return None;
    }
    let mut best = None;
    if let Ok(entries) = fs::read_dir(root.join("PLAYLIST")) {
        for e in entries.flatten().take(4096) {
            let f = e.path();
            if !ext(&f, "mpls") {
                continue;
            }
            if let Some(m) = parse(&f) {
                if best.as_ref().is_none_or(|(d, _)| m.duration > *d) {
                    best = Some((m.duration, f))
                }
            }
        }
    }
    best.map(|(_, f)| f).or_else(|| {
        fs::read_dir(root.join("STREAM"))
            .ok()?
            .flatten()
            .filter(|e| ext(&e.path(), "m2ts"))
            .max_by_key(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
            .map(|e| e.path())
    })
}
pub fn title(p: &Path) -> Option<&str> {
    if !ext(p, "mpls") {
        return None;
    }
    p.ancestors().nth(3)?.file_name()?.to_str()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires PULSO_SAMPLES"]
    fn feature() {
        let dir = PathBuf::from(std::env::var_os("PULSO_SAMPLES").unwrap()).join("disco");
        let path = main_feature(&dir).unwrap();
        let m = parse(&path).unwrap();
        assert_eq!(m.duration, 9000);
        assert_eq!(m.clips.len(), 2);
        assert_eq!(m.locate(5500), (1, 500));
        assert_eq!(m.locate(4999), (0, 4999));
        assert_eq!(crate::library::collect(vec![dir]), vec![path]);
    }
}
