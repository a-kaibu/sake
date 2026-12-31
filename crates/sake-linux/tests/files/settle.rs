//! 機械ごとに違う欄 (置き場所の番号・ファイルの番号・時刻) を、答えから除く。

use sake_ordered::BTreeMap;
use std::fmt::Write as _;

use sake_linux::abi::Abi;

/// 答えの、状態の並びの形。機械ごとに違う欄を比べないために要る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// そのまま比べる。
    Whole,
    /// stat64。
    Wide,
    /// stat。
    Narrow,
    /// Arm64 の stat。
    Long,
    /// x86-64 の stat。
    Sixty,
    /// statx。変えた時刻を頼んだかも持つ。
    Extended { changes: bool },
    /// 今のディレクトリの名前。
    Current,
    /// getdents64 (広い形) か getdents の、名前の並び。
    Listing { wide: bool },
    /// readdir の、名前一つ。
    One,
}

/// `abi` のシステムコールの行 `line` の、答えの形。
fn shown(abi: Abi, line: &str) -> Shown {
    let mut words = line.split(' ');
    let number = words.next().unwrap_or("");
    let mut extended = || Shown::Extended { changes: words.nth(3).is_some_and(|mask| mask.parse::<u32>().unwrap() & 0xC0 == 0xC0) };
    if abi == Abi::Arm64 {
        return match number {
            "79" | "80" => Shown::Long,
            "291" => extended(),
            "17" => Shown::Current,
            "61" => Shown::Listing { wide: true },
            _ => Shown::Whole,
        };
    }
    if abi == Abi::X64 {
        return match number {
            "4" | "5" | "6" | "262" => Shown::Sixty,
            "332" => extended(),
            "79" => Shown::Current,
            // (64 ビットの linux_dirent と linux_dirent64 は、番号と長さの位置が同じ)
            "78" | "217" => Shown::Listing { wide: true },
            _ => Shown::Whole,
        };
    }
    match number {
        "195" | "196" | "197" | "300" => Shown::Wide,
        "106" | "107" | "108" => Shown::Narrow,
        "383" => extended(),
        "183" => Shown::Current,
        "220" => Shown::Listing { wide: true },
        "141" => Shown::Listing { wide: false },
        "89" => Shown::One,
        _ => Shown::Whole,
    }
}

/// ファイルの番号を、その場面で初めて見た順の番号にする。
#[derive(Default)]
struct Numbers(BTreeMap<(bool, Vec<u8>), u8>);

impl Numbers {
    /// 列挙の中の、木のファイルの番号。
    fn listed(&mut self, field: &mut [u8]) {
        let mut number = field.to_vec();
        number.resize(8, 0);
        self.rename(false, &mut number);
        field.copy_from_slice(&number[..field.len()]);
    }

    /// パイプの番号は、木のファイルの番号と別に数える (置き場所が違うので、同じ番号でも別のもの)。
    fn rename(&mut self, pipe: bool, field: &mut [u8]) {
        let next = u8::try_from(self.0.len() % 251).unwrap();
        let new = *self.0.entry((pipe, field.to_vec())).or_insert(next);
        field.fill(new);
    }
}

pub(super) fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect()
}

/// 場面の `~` の行の時刻。時刻の欄を、それより後の行の順にする。
#[derive(Default)]
struct Ticks(Vec<(u64, u32)>);

impl Ticks {
    /// 秒が `wide` バイトの、時刻の欄を、その時刻までの `~` の行の数にする。場面の始まりから一日より離れた、頼んで入れた時刻はそのまま残す。
    fn rank(&self, field: &mut [u8], wide: usize) {
        let (seconds, nanos) = field.split_at(wide);
        let mut seconds = seconds.to_vec();
        seconds.resize(8, 0);
        let time = (u64::from_le_bytes(seconds.try_into().unwrap()), u32::from_le_bytes(nanos[..4].try_into().unwrap()));
        if self.0.first().is_some_and(|first| first.0.abs_diff(time.0) > 86_400) {
            return;
        }
        let rank = self.0.iter().filter(|tick| **tick <= time).count();
        field.fill(u8::try_from(rank).unwrap());
    }
}

/// 答え `line` から、機械ごとに違う欄 (置き場所の番号・ファイルの番号・時刻) を除く。時刻は、`~` の行のどれより後かだけを残す。
fn settled(shown: Shown, line: &str, base: &str, numbers: &mut Numbers, ticks: &Ticks) -> String {
    let Some((result, bytes)) = line.split_once(' ') else { return line.to_owned() };
    if result.starts_with('-') && shown != Shown::Current {
        return line.to_owned();
    }
    let len = match shown {
        Shown::Whole => return line.to_owned(),
        Shown::Current | Shown::Listing { .. } | Shown::One => bytes.len(),
        Shown::Wide => 192,
        Shown::Narrow => 128,
        Shown::Long => 256,
        Shown::Sixty => 288,
        Shown::Extended { .. } => 512,
    };
    // (途中で止まった実行の、最後の行)
    if bytes.len() != len {
        return line.to_owned();
    }
    let mut bytes = unhex(bytes);
    match shown {
        Shown::Whole => return line.to_owned(),
        Shown::Current => {
            let name = String::from_utf8_lossy(bytes.split(|byte| *byte == 0).next().unwrap_or(&[])).into_owned();
            let name = name.strip_prefix(base).unwrap_or(&name).trim_start_matches('/').to_owned();
            return if result.starts_with('-') { result.to_owned() } else { name };
        }
        Shown::Listing { wide } => {
            // (答えは、並びの長さの和。その後ろは書かれていない)
            let mut rest = &mut bytes[..result.parse().unwrap()];
            while !rest.is_empty() {
                let (number, len) = if wide { (8, &rest[16..18]) } else { (4, &rest[8..10]) };
                let len = u16::from_le_bytes(len.try_into().unwrap());
                let (record, after) = rest.split_at_mut(len.into());
                numbers.listed(&mut record[..number]);
                rest = after;
            }
        }
        Shown::One if result == "1" => numbers.listed(&mut bytes[..4]),
        Shown::One => {}
        Shown::Wide => {
            let pipe = bytes[17] & 0xF0 == 0x10;
            numbers.rename(pipe, &mut bytes[88..96]);
            bytes[0..8].fill(0);
            bytes[12..16].fill(0);
            bytes[64..88].chunks_mut(8).for_each(|field| ticks.rank(field, 4));
        }
        Shown::Narrow => {
            let mut wide = bytes[4..8].to_vec();
            wide.resize(8, 0);
            numbers.rename(bytes[9] & 0xF0 == 0x10, &mut wide);
            bytes[4..8].copy_from_slice(&wide[..4]);
            bytes[0..4].fill(0);
            bytes[32..56].chunks_mut(8).for_each(|field| ticks.rank(field, 4));
        }
        Shown::Long | Shown::Sixty => {
            // (mode の位置は CPU で違う。番号と時刻の位置は同じ)
            let mode = if shown == Shown::Long { 17 } else { 25 };
            numbers.rename(bytes[mode] & 0xF0 == 0x10, &mut bytes[8..16]);
            bytes[0..8].fill(0);
            bytes[72..120].chunks_mut(16).for_each(|field| ticks.rank(field, 8));
        }
        Shown::Extended { changes } => {
            let pipe = bytes[29] & 0xF0 == 0x10;
            numbers.rename(pipe, &mut bytes[32..40]);
            // 欄の印のうち基本の外、置き場所の性質、時刻、置き場所の番号と、その後ろの新しい欄。
            bytes[1] &= 0xF;
            // 6.13 からの Linux は、頼まれない mtime と ctime の印と値を落とす。それより前と sake は、いつも答える。
            bytes[0] |= 0xC0;
            if !changes {
                bytes[96..128].fill(0);
            }
            bytes[8..16].fill(0);
            bytes[56..64].fill(0);
            bytes[128..256].fill(0);
            let born = bytes[1] & 8 != 0;
            // (二つ目は作った時刻で、答えられたときだけ)
            bytes[64..128].chunks_mut(16).enumerate().filter(|(at, _)| *at != 1 || born).for_each(|(_, field)| ticks.rank(field, 8));
        }
    }
    bytes.iter().fold(format!("{result} "), |mut text, byte| {
        write!(text, "{byte:02x}").unwrap();
        text
    })
}

/// `abi` のシステムコールの行 `lines` への答え `out` の全ての行の、機械ごとに違う欄を除く。
pub(super) fn settle(abi: Abi, lines: &str, out: &str, base: &str) -> String {
    let (mut numbers, mut ticks) = (Numbers::default(), Ticks::default());
    let mut text = String::new();
    for (line, answer) in lines.lines().zip(out.lines()) {
        if line == "@" {
            (numbers, ticks) = (Numbers::default(), Ticks::default());
        }
        if line == "~" {
            let (seconds, nanos) = answer.split_once(' ').unwrap_or(("0", "0"));
            ticks.0.push((seconds.parse().unwrap(), nanos.parse().unwrap()));
            text.push_str("~\n");
            continue;
        }
        text.push_str(&settled(shown(abi, line), answer, base, &mut numbers, &ticks));
        text.push('\n');
    }
    text
}
