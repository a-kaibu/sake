//! JPEG の読み方の試験。

use super::Shrink;
use crate::{Rect, Size};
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

#[test]
fn tmp_rows() {
    let header = include_str!("../../../../../guest/wicjpeg.h");
    let text = std::fs::read_to_string("/tmp/p/wicjrows.txt").unwrap().replace('\r', "");
    let files = files(header);
    let mut lines = text.lines().peekable();
    let (mut good, mut bad) = (0, 0);
    for (name, data) in files.iter().take(80) {
        while lines.next().is_some_and(|line| line != *name) {}
        while let Some(line) = lines.next_if(|line| line.contains('=') || line.contains(',')) {
            if line.starts_with(' ') { continue; }
            let words: Vec<u32> = line.split([' ', ',', '=']).filter_map(|w| u32::from_str_radix(w.strip_prefix("0x")?, 16).ok()).collect();
            let Ok(whole) = super::read(data, Shrink::Whole) else { continue };
            let [x, y, w, h, copy, want] = words[..] else { panic!("{line}") };
            if copy != 0 { continue; }
            let mine = |y| u32::from_str_radix(&part(&whole, [x, y, w, h]), 16).unwrap();
            if mine(y) == want { good += 1 } else { bad += 1; if bad < 90 { println!("{name} {line} {:?} same {:?}", whole.size, (0..=whole.size.height - h).filter(|&y| mine(y) == want).collect::<Vec<_>>()); } }
        }
    }
    println!("{good} {bad}");
}
