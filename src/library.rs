use crate::{disc, tags::Info};
use std::{
    collections::HashMap,
    fs,
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
#[derive(Clone, Debug)]
pub struct Track {
    pub file: PathBuf,
    pub video: bool,
    pub favorite: bool,
    pub ms: i64,
    pub resume: i64,
    pub info: Info,
}
impl Track {
    pub fn album(&self) -> &str {
        if disc::ext(&self.file, "mpls") {
            return "Blu-ray";
        }
        if self.info.album.is_empty() {
            self.folder()
        } else {
            &self.info.album
        }
    }
    pub fn format(&self) -> String {
        if disc::ext(&self.file, "mpls") {
            "Blu-ray".into()
        } else {
            self.file
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_uppercase()
        }
    }
    pub fn title(&self) -> &str {
        if let Some(t) = disc::title(&self.file) {
            return t;
        }
        self.file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Sem título")
    }
    pub fn folder(&self) -> &str {
        self.file
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
    }
}
pub fn kind(p: &Path) -> Option<bool> {
    match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp3" => Some(false),
        "mp4" | "mkv" | "m4v" | "mov" | "avi" | "wmv" | "asf" | "webm" | "ts" | "m2ts" | "mts"
        | "mpls" | "mpg" | "mpeg" | "m2v" | "3gp" | "3g2" | "vob" => Some(true),
        _ => None,
    }
}
pub fn collect(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    for p in paths {
        if p.is_dir() {
            dirs.push(p)
        } else if disc::ext(&p, "bdmv") {
            if let Some(f) = disc::main_feature(&p) {
                files.push(f)
            }
        } else if kind(&p).is_some() {
            files.push(p)
        } else if p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("m3u8") || e.eq_ignore_ascii_case("m3u"))
        {
            if let Ok(t) = fs::read_to_string(&p) {
                for line in t
                    .trim_start_matches('\u{feff}')
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.starts_with('#') && !s.is_empty())
                {
                    let entry = p.parent().unwrap_or(Path::new(".")).join(line);
                    if kind(&entry).is_some() && entry.is_file() {
                        files.push(entry)
                    }
                }
            }
        }
    }
    let first = files.len();
    while let Some(dir) = dirs.pop() {
        if (dir.join("BDMV").is_dir()
            || dir
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("BDMV")))
            && !dir.ends_with("STREAM")
        {
            if let Some(f) = disc::main_feature(&dir) {
                files.push(f);
                continue;
            }
        }
        if let Ok(items) = fs::read_dir(dir) {
            for e in items.flatten() {
                if let Ok(t) = e.file_type() {
                    if t.is_dir() && !t.is_symlink() {
                        dirs.push(e.path())
                    } else if t.is_file() && kind(&e.path()).is_some() {
                        files.push(e.path())
                    }
                }
            }
        }
    }
    files[first..].sort_by_cached_key(|p| {
        std::cmp::Reverse(
            p.metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH),
        )
    });
    files
}
// Keep track 2 ahead of track 10 and use the Windows collation order for accents.
struct Natural(Vec<u16>);
impl Natural {
    fn new(text: &str) -> Self {
        Self(crate::wide(text))
    }
}
impl Ord for Natural {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        #[link(name = "shlwapi")]
        extern "system" {
            fn StrCmpLogicalW(x: *const u16, y: *const u16) -> i32;
        }
        unsafe { StrCmpLogicalW(self.0.as_ptr(), other.0.as_ptr()).cmp(&0) }
    }
}
impl PartialOrd for Natural {
    fn partial_cmp(&self, rhs: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(rhs))
    }
}
impl PartialEq for Natural {
    fn eq(&self, rhs: &Self) -> bool {
        self.cmp(rhs).is_eq()
    }
}
impl Eq for Natural {}
pub const ORDER: [&str; 6] = [
    "Adicionados",
    "Data ↓",
    "Data ↑",
    "Nome A–Z",
    "Nome Z–A",
    "Álbuns",
];
pub struct Library {
    pub order: [usize; 2],
    pub only_album: Option<String>,
    pub tracks: Vec<Track>,
    pub video: bool,
    pub fav: bool,
    pub query: String,
    pub visible: Vec<usize>,
    pub current: Option<usize>,
    pub vol: u8,
    pub shuffle: bool,
    pub repeat: u8,
    pub queue: Vec<usize>,
    imported: Vec<usize>,
    seed: u64,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            order: [0; 2],
            only_album: None,
            tracks: vec![],
            video: false,
            fav: false,
            query: String::new(),
            visible: vec![],
            current: None,
            vol: 65,
            shuffle: false,
            repeat: 0,
            queue: vec![],
            imported: vec![],
            seed: SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64
                | 1,
        }
    }
}
impl Library {
    pub fn load(file: &Path) -> Self {
        let mut l = Self::default();
        if let Ok(t) = fs::read_to_string(file) {
            let mut lines = t.lines();
            if let Some(h) = lines.next() {
                let mut h = h.split_whitespace();
                l.vol = h.next().and_then(|s| s.parse().ok()).unwrap_or(65).min(100);
                l.shuffle = h.next() == Some("1");
                l.repeat = h.next().and_then(|s| s.parse().ok()).unwrap_or(0).min(2);
                l.video = h.next() == Some("1");
                l.current = h.next().and_then(|s| s.parse().ok());
                for order in &mut l.order {
                    *order = h
                        .next()
                        .and_then(|s| s.parse().ok())
                        .filter(|&n| n < ORDER.len())
                        .unwrap_or(0)
                }
            }
            for s in lines {
                let mut data = s.splitn(4, '\t');
                let favorite = data.next() == Some("1");
                let ms = data
                    .next()
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(0)
                    .clamp(0, 1_000_000_000_000);
                let resume = data
                    .next()
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(0)
                    .clamp(0, ms);
                if let Some(p) = data.next() {
                    let file = PathBuf::from(p);
                    if let Some(video) = kind(&file) {
                        l.tracks.push(Track {
                            file,
                            video,
                            favorite,
                            ms,
                            resume,
                            info: Info::default(),
                        })
                    }
                }
            }
        }
        l.current = l.current.filter(|&n| n < l.tracks.len());
        l.filter();
        if let Some(i) = l.current {
            l.make_queue(i)
        }
        l
    }
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(p) = file.parent() {
            fs::create_dir_all(p)?
        }
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        {
            let mut w = BufWriter::new(fs::File::create(&tmp)?);
            writeln!(
                w,
                "{} {} {} {} {} {} {}",
                self.vol,
                self.shuffle as u8,
                self.repeat,
                self.video as u8,
                self.current.unwrap_or(usize::MAX),
                self.order[0],
                self.order[1]
            )?;
            for t in &self.tracks {
                writeln!(
                    w,
                    "{}\t{}\t{}\t{}",
                    t.favorite as u8,
                    t.ms,
                    t.resume,
                    t.file.display()
                )?
            }
            w.flush()?;
        }
        fs::rename(tmp, file)
    }
    pub fn export(&self, path: &Path) -> io::Result<()> {
        let mut w = BufWriter::new(fs::File::create(path)?);
        writeln!(w, "#EXTM3U")?;
        for &i in &self.visible {
            writeln!(w, "{}", self.tracks[i].file.display())?
        }
        w.flush()
    }
    #[cfg(test)]
    pub fn add(&mut self, paths: Vec<PathBuf>) -> Option<usize> {
        self.insert(paths.into_iter().map(|p| (p, Info::default())).collect())
    }
    pub fn insert(&mut self, paths: Vec<(PathBuf, Info)>) -> Option<usize> {
        let mut map: HashMap<_, _> = self
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.file.to_string_lossy().to_lowercase(), i))
            .collect();
        let mut first = None;
        self.imported.clear();
        for (file, info) in paths {
            if let Some(video) = kind(&file) {
                let i = *map
                    .entry(file.to_string_lossy().to_lowercase())
                    .or_insert_with(|| {
                        self.tracks.push(Track {
                            file,
                            video,
                            ms: 0,
                            resume: 0,
                            favorite: false,
                            info: Info::default(),
                        });
                        self.tracks.len() - 1
                    });
                self.tracks[i].info = info;
                first.get_or_insert(i);
                self.imported.push(i);
            }
        }
        if let Some(i) = first {
            self.video = self.tracks[i].video;
            self.query.clear();
            self.only_album = None;
            self.fav = false
        }
        self.filter();
        first
    }
    pub fn use_imported_queue(&mut self, i: usize) {
        let mut seen = std::collections::HashSet::new();
        self.queue.clear();
        self.queue
            .extend(self.imported.drain(..).filter(|n| seen.insert(*n)));
        if self.shuffle {
            self.mix(1)
        }
        debug_assert_eq!(self.queue.first(), Some(&i));
    }
    pub fn sort(&self) -> usize {
        self.order[self.video as usize]
    }
    pub fn filter(&mut self) {
        let q = self.query.to_lowercase();
        self.visible.clear();
        self.visible.extend(
            self.tracks
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.video == self.video
                        && self.only_album.as_ref().is_none_or(|a| t.album() == a)
                        && (!self.fav || t.favorite)
                        && (q.is_empty()
                            || t.title().to_lowercase().contains(&q)
                            || t.folder().to_lowercase().contains(&q)
                            || t.info.artist.to_lowercase().contains(&q)
                            || t.album().to_lowercase().contains(&q))
                })
                .map(|(i, _)| i),
        );
        let tracks = &self.tracks;
        match self.sort() {
            1 => self
                .visible
                .sort_by_key(|&n| std::cmp::Reverse(tracks[n].info.modified)),
            2 => self.visible.sort_by_key(|&n| tracks[n].info.modified),
            3 => self
                .visible
                .sort_by_cached_key(|&n| Natural::new(tracks[n].title())),
            4 => self
                .visible
                .sort_by_cached_key(|&n| std::cmp::Reverse(Natural::new(tracks[n].title()))),
            5 => self.visible.sort_by_cached_key(|&n| {
                let t = &tracks[n];
                (
                    Natural::new(t.album()),
                    t.info.disc,
                    t.info.number,
                    Natural::new(t.title()),
                )
            }),
            _ => (),
        }
    }
    fn mix(&mut self, start: usize) {
        for i in (start + 1..self.queue.len()).rev() {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            self.queue
                .swap(i, start + (self.seed as usize % (i + 1 - start)));
        }
    }
    pub fn make_queue(&mut self, i: usize) {
        self.current = Some(i);
        if self.visible.contains(&i) {
            self.queue.clone_from(&self.visible)
        } else {
            self.queue = self
                .tracks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.video == self.tracks[i].video)
                .map(|(n, _)| n)
                .collect()
        }
        if self.shuffle {
            if let Some(n) = self.queue.iter().position(|&x| x == i) {
                self.queue.swap(0, n);
                self.mix(1)
            }
        }
    }
    pub fn step(&mut self, back: bool, auto: bool) -> Option<usize> {
        let Some(i) = self.current else {
            return self.visible.first().copied();
        };
        if auto && self.repeat == 2 {
            return Some(i);
        }
        let n = self.queue.iter().position(|&x| x == i)?;
        if back {
            return self
                .queue
                .get(if n == 0 { self.queue.len() - 1 } else { n - 1 })
                .copied();
        }
        if n + 1 == self.queue.len() {
            if auto && self.repeat == 0 {
                return None;
            }
            if self.shuffle && self.queue.len() > 1 {
                self.mix(0);
                if self.queue[0] == i {
                    self.queue.swap(0, 1)
                }
            }
            return self.queue.first().copied();
        }
        Some(self.queue[n + 1])
    }
    pub fn remove(&mut self, i: usize) {
        self.tracks.remove(i);
        self.current = self
            .current
            .filter(|&n| n != i)
            .map(|n| n - usize::from(n > i));
        self.queue.retain(|&n| n != i);
        for x in &mut self.queue {
            if *x > i {
                *x -= 1
            }
        }
        self.filter()
    }
}
pub fn time(ms: i64) -> String {
    let t = ms.max(0) / 1000;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Library {
        let mut l = Library::default();
        l.add(
            ["A.mp3", "B.MP3", "c.mp4", "a.MP3", "D.mp3"]
                .into_iter()
                .map(PathBuf::from)
                .collect(),
        );
        l.make_queue(0);
        l
    }
    #[test]
    fn formats() {
        let l = example();
        assert_eq!(l.tracks.len(), 4);
        assert_eq!(&l.visible, &[0, 1, 3]);
        assert!(kind(Path::new("a.mp3.exe")).is_none())
    }
    #[test]
    fn navigation() {
        let mut l = example();
        assert_eq!(l.step(true, false), Some(3));
        l.current = Some(3);
        assert_eq!(l.step(false, true), None);
        l.repeat = 1;
        assert_eq!(l.step(false, true), Some(0));
        l.repeat = 2;
        assert_eq!(l.step(false, true), Some(3))
    }
    #[test]
    fn shuffle() {
        let mut l = example();
        l.shuffle = true;
        l.make_queue(1);
        assert_eq!(l.queue[0], 1);
        l.queue.sort();
        assert_eq!(l.queue, [0, 1, 3]);
    }
    #[test]
    fn removal() {
        let mut l = example();
        l.current = Some(3);
        l.remove(0);
        assert_eq!(l.current, Some(2));
        assert_eq!(l.queue, [0, 2]);
        l.remove(2);
        assert_eq!(l.current, None)
    }
    #[test]
    fn persistence() {
        let mut l = example();
        l.tracks[0].favorite = true;
        l.vol = 38;
        let p = std::env::temp_dir().join(format!("pulso-test-{}.dat", std::process::id()));
        l.save(&p).unwrap();
        let mut r = Library::load(&p);
        fs::remove_file(p).unwrap();
        r.fav = true;
        r.filter();
        assert_eq!(r.visible, [0]);
        assert_eq!(r.vol, 38)
    }
    #[test]
    fn imported_order() {
        let mut l = example();
        let i = l
            .add(
                ["D.mp3", "A.mp3", "c.mp4", "D.mp3"]
                    .into_iter()
                    .map(PathBuf::from)
                    .collect(),
            )
            .unwrap();
        l.use_imported_queue(i);
        assert_eq!(l.queue, [3, 0, 2]);
    }
    #[test]
    fn sort_and_search() {
        let mut l = example();
        let previous = l.current;
        for (i, (name, track, day)) in [(0, ("Z", 1, 1)), (1, ("Água", 2, 3)), (3, ("Água", 1, 2))]
        {
            let t = &mut l.tracks[i];
            t.info.album = name.into();
            t.info.number = track;
            t.info.modified = day;
        }
        for (order, exp) in [
            (1, [1, 3, 0]),
            (2, [0, 3, 1]),
            (3, [0, 1, 3]),
            (4, [3, 1, 0]),
            (5, [3, 1, 0]),
        ] {
            l.order[0] = order;
            l.filter();
            assert_eq!(l.visible, exp);
            assert_eq!(l.current, previous);
        }
        l.query = "água".into();
        l.filter();
        assert_eq!(l.visible, [3, 1]);
        l.video = true;
        l.query.clear();
        l.filter();
        assert_eq!(l.visible, [2]);
        assert_eq!(l.sort(), 0);
    }
    #[test]
    fn natural_sort() {
        assert!(Natural::new("Parte 2") < Natural::new("Parte 10"))
    }
    #[test]
    fn clock() {
        assert_eq!(time(3_665_000), "1:01:05");
        assert_eq!(time(59999), "00:59")
    }
}
