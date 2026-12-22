//! JPEG の読み方の試験。

use super::{Reading, Shrink};
use crate::file::{Picture, Reads};
use crate::file::tests::{blocks, code, digest, files, number, opened, part, value};

/// 名前が `wanted` に合う JPEG を、記録の答えと全ての画素の FNV-1a と比べる。比べた数を返す。
fn photographs(wanted: impl Fn(&str) -> bool) -> usize {
    let header = include_str!("../../../../../guest/wicjpeg.h");
    let golden = include_str!("../../../../../guest/wicjpeg.golden");
    let files = files(header);
    let blocks = blocks(golden, &files.iter().map(|(name, _)| *name).collect::<Vec<_>>());
    assert_eq!((files.len(), blocks.len()), (230, 230));
    let chosen: Vec<_> = files.iter().zip(blocks).filter(|((name, _), _)| wanted(name)).collect();
    for ((name, data), lines) in &chosen {
        let Some(picture) = opened(name, data, lines) else { continue };
        // 読めない画素では、バッファは初めの 0xcc のまま残る。
        let (width, height) = (picture.size.width, picture.size.height);
        let (answer, digest) = match &picture.pixels {
            Ok(_) => (0, part(&picture, [0, 0, width, height])),
            Err(fault) => {
                let len = [width, u32::from(picture.format.bits() / 8), height].map(u64::from).into_iter().product::<u64>();
                (code(*fault), format!("{:08x}", digest(std::iter::repeat_n(0xcc, usize::try_from(len).unwrap()))))
            }
        };
        assert_eq!(value(lines, "pixels").map(number), Some(answer), "{name}");
        assert_eq!(value(lines, "digest"), Some(format!("0x{digest}").as_str()), "{name}");
    }
    chosen.len()
}

#[test]
fn jpegs_match_the_reference() {
    assert_eq!(photographs(|name| !name.contains("cut-") && !name.contains("restart") && !name.contains("spoiled")), 182);
}

#[test]
fn cut_jpegs_end_with_the_end_marker() {
    assert_eq!(photographs(|name| name.contains("cut-")), 22);
}

#[test]
fn lost_restarts_are_found_again() {
    assert_eq!(photographs(|name| name.contains("restart") && !name.contains("cut-")), 8);
}

#[test]
fn broken_jpegs_answer_as_windows() {
    assert_eq!(photographs(|name| name.contains("spoiled")), 18);
}

/// 記録の写しの、全ての画素の FNV-1a。
fn hashed(picture: &Picture, rows: &[u32]) -> u32 {
    let mut bytes = Vec::new();
    for &y in rows {
        bytes.extend_from_slice(picture.pixels.as_ref().unwrap().row(y));
    }
    bytes.into_iter().fold(0x811c_9dc5, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// 行を飛ばす写しの三つ組ごとに、見える行が Windows と同じ。飛ばしても残らない絵は、いつも求めた行。
#[test]
fn skipped_rows_match_windows() {
    let golden = include_str!("../../../../../guest/wicskip.golden").replace('\r', "");
    let mut lines = golden.lines().peekable();
    let (mut checked, mut stale) = (0, 0);
    for (name, data) in files(include_str!("../../../../../guest/wicjpeg.h")) {
        if lines.next_if_eq(&name).is_none() {
            continue;
        }
        let picture = super::read(&data, Shrink::Whole).unwrap();
        let Reads::Blocks { groups } = picture.reads else { panic!("{name}") };
        let mut reading = Reading::default();
        while let Some(line) = lines.next_if(|line| line.contains("=0x") || line.contains(',')) {
            let (kind, words) = line.trim_start().split_once(' ').unwrap_or((line, ""));
            if !matches!(kind, "new" | "on" | "far") {
                continue;
            }
            if kind == "new" {
                reading = Reading::default();
            }
            let words: Vec<u32> = words.split([' ', ',']).map(number).collect();
            let [y, height, answer, hash] = words[..] else { panic!("{line}") };
            // 読めない画素の絵。
            if answer != 0 {
                assert!(picture.pixels.is_err());
                continue;
            }
            let mut rows = Vec::new();
            for y in y..y + height {
                let (row, next) = groups.map_or((y, Reading::after(y)), |groups| groups.read(reading, y));
                reading = next;
                rows.push(row);
                stale += u32::from(row != y);
            }
            assert_eq!(hashed(&picture, &rows), hash, "{name} {line} {rows:?}");
            checked += 1;
        }
    }
    assert_eq!((checked, stale), (2791, 96));
}

#[test]
fn shrunk_jpegs_match_windows() {
    let files = files(include_str!("../../../../../guest/wicshrink.h"));
    let golden = include_str!("../../../../../guest/wicshrink.golden");
    let sections = blocks(golden, &files.iter().map(|(name, _)| *name).collect::<Vec<_>>());
    assert_eq!(files.len(), sections.len());
    let mut count = 0;
    for ((name, data), lines) in files.iter().zip(sections) {
        for shrink in [Shrink::Half, Shrink::Quarter, Shrink::Eighth] {
            let picture = crate::file::shrunk(data, shrink).unwrap();
            // 縮めた大きさちょうどの、色を混ぜない大きさの変換は、縮めて読んだ画素をそのまま答える。
            let wanted = format!("  scale=0x{:08x},0x{:08x} 0x00000000 0x00000000 ", picture.size.width, picture.size.height);
            for line in lines.iter().take_while(|line| !line.starts_with(" through")).filter_map(|line| line.trim_end().strip_prefix(&wanted)) {
                let last = line.rsplit(' ').next().map(number);
                assert_eq!(last, Some(hashed(&picture, &(0..picture.size.height).collect::<Vec<_>>())), "{name} {shrink:?} {line}");
                count += 1;
            }
        }
    }
    assert_eq!(count, 20);
}
