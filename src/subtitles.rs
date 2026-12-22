//! Plain text cues on the same millisecond timeline as the player.
use std::{fs::File, io::Read, path::Path};

#[derive(Default)]
pub struct Captions(Vec<Cue>);
struct Cue {
    start: i64,
    end: i64,
    text: String,
}

fn timestamp(s: &str) -> Option<i64> {
    let (time, fraction) = s.split_once([',', '.'])?;
    let mut parts = time.rsplit(':');
    let number = |s: &str| {
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse::<i64>().ok())
            .flatten()
    };
    let sec = number(parts.next()?)?;
    let min = number(parts.next()?)?;
    let hour = number(parts.next().unwrap_or("0"))?;
    if sec >= 60 || min >= 60 || hour > 999 || parts.next().is_some() || fraction.len() != 3 {
        return None;
    }
    Some(((hour * 60 + min) * 60 + sec) * 1000 + number(fraction)?)
}

impl Captions {
    pub fn load(path: &Path) -> Option<Self> {
        let mut text = String::new();
        const LIMIT: u64 = 4 * 1024 * 1024;
        File::open(path)
            .ok()?
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .ok()?;
        if text.len() as u64 > LIMIT {
            return None;
        }
        Self::parse(&text)
    }
    pub fn discover(media: &Path) -> Self {
        ["srt", "vtt"]
            .into_iter()
            .find_map(|ext| Self::load(&media.with_extension(ext)))
            .unwrap_or_default()
    }
    fn parse(input: &str) -> Option<Self> {
        let mut lines = input.trim_start_matches('\u{feff}').lines().map(str::trim);
        let mut cues = Vec::new();
        while let Some(line) = lines.next() {
            let Some((start, end)) = line.split_once("-->") else {
                continue;
            };
            let Some(start) = timestamp(start.trim()) else {
                continue;
            };
            let Some(end) = end.split_whitespace().next().and_then(timestamp) else {
                continue;
            };
            let mut text = String::new();
            for part in lines.by_ref().take_while(|s| !s.is_empty()) {
                let mut tag = false;
                for ch in part.chars() {
                    match ch {
                        '<' => tag = true,
                        '>' if tag => tag = false,
                        _ if !tag && !ch.is_control() => text.push(ch),
                        _ => (),
                    }
                }
                text.push('\n');
            }
            if start < end && !text.trim().is_empty() {
                cues.push(Cue {
                    start,
                    end,
                    text: text.trim().chars().take(1024).collect(),
                });
            }
        }
        cues.sort_by_key(|c| c.start);
        (!cues.is_empty()).then_some(Self(cues))
    }
    pub fn present(&self) -> bool {
        !self.0.is_empty()
    }
    pub fn at(&self, position: i64) -> &str {
        let n = self.0.partition_point(|c| c.start <= position);
        self.0[..n]
            .last()
            .filter(|c| position < c.end)
            .map_or("", |c| &c.text)
    }
}

#[test]
fn timed_captions() {
    let c=Captions::parse("\u{feff}1\r\n00:00:01,020 --> 00:00:02,000\r\n<i>Ação</i>\r\nBrasil\r\n\r\n2\n00:00:04,000 --> 00:00:05,000\nFim").unwrap();
    assert_eq!(c.at(1019), "");
    assert_eq!(c.at(1020), "Ação\nBrasil");
    assert_eq!(c.at(2000), "");
    assert_eq!(c.at(4500), "Fim");
    assert_eq!(c.at(1500), "Ação\nBrasil");
    let v = Captions::parse("WEBVTT\n\n00:05.000 --> 00:07.125 align:start\nTeste").unwrap();
    assert_eq!(v.at(7124), "Teste");
    assert!(Captions::parse("00:71.000 --> 00:72.000\nErro").is_none());
    assert!(Captions::parse("00:03.000 --> 00:01.000\nErro").is_none());
}
