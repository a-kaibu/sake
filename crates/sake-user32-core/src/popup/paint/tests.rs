use proptest::prelude::*;
use sake_geom::{Rect, Size};

use super::{Fill, Mark, paint};
use crate::popup::{Gutter, Layout, Row, layout};

const RECORD: &str = include_str!("../draw.record");

/// 記録の画素の長方形一つ: 行ごとの色 (RRGGBB)。
fn pictures() -> Vec<Vec<Vec<u32>>> {
    let mut all: Vec<Vec<Vec<u32>>> = Vec::new();
    let mut open = false;
    for line in RECORD.lines() {
        if line == "pixels" {
            all.push(Vec::new());
            open = true;
            continue;
        }
        let Some(rows) = all.last_mut().filter(|_| open) else { continue };
        if line.get(3..4) == Some("=") {
            let last = rows.last().cloned().unwrap_or_default();
            rows.push(last);
        } else if line.get(3..4) == Some(" ") {
            let mut row = Vec::new();
            for run in line.get(4..).unwrap_or_default().split(' ') {
                let Some((count, color)) = run.split_once(':') else { continue };
                let count = usize::from_str_radix(count, 16).unwrap_or(0);
                let color = u32::from_str_radix(color, 16).unwrap_or(u32::MAX);
                row.extend(std::iter::repeat_n(color, count));
            }
            rows.push(row);
        } else {
            open = false;
        }
    }
    all
}

/// 長方形の列を塗った画素。
fn painted(size: Size<i32>, fills: &[Fill]) -> Vec<Vec<u32>> {
    (0..size.height)
        .map(|y| {
            (0..size.width)
                .map(|x| fills.iter().rev().find(|fill| fill.at.contains(sake_geom::Point { x, y })).map_or(u32::MAX, |fill| u32::from(fill.shade).saturating_mul(0x01_0101)))
                .collect()
        })
        .collect()
}

/// 名前かアクセラレータの文字の描かれる所か。
fn lettered(layout: &Layout, marks: &[Mark], at: sake_geom::Point<i32>) -> bool {
    layout.rows.iter().zip(marks).any(|(row, mark)| {
        let words = Rect { left: 35, top: row.top.saturating_add(4), right: row.right.saturating_sub(20), bottom: row.top.saturating_add(19) };
        *mark != Mark::Separator && words.contains(at)
    })
}

fn differences(rows: &[Row], marks: &[Mark], selected: Option<usize>, picture: &[Vec<u32>]) -> Vec<(i32, i32, u32, u32)> {
    let laid = layout(rows, Gutter::Plain).unwrap();
    let drawn = painted(laid.size, &paint(&laid, marks, selected).unwrap());
    assert_eq!((drawn.len(), drawn.first().map(Vec::len)), (picture.len(), picture.first().map(Vec::len)));
    let mut wrong = Vec::new();
    for (y, (ours, theirs)) in (0..).zip(drawn.iter().zip(picture)) {
        for (x, (&ours, &theirs)) in (0..).zip(ours.iter().zip(theirs)) {
            if ours != theirs && !lettered(&laid, marks, sake_geom::Point { x, y }) {
                wrong.push((x, y, ours, theirs));
            }
        }
    }
    wrong
}

/// 記録の 7 枚の、文字の描かれる所の外の全ての画素。
#[test]
fn the_pixels_outside_the_words_match_windows() {
    const fn entry(name: i32) -> Row {
        Row::Entry { name, accelerator: None }
    }
    let plain = [entry(29), entry(18)];
    let plain_marks = [Mark::Plain, Mark::Plain];
    let marks_rows = [Row::Entry { name: 24, accelerator: Some(33) }, Row::Separator, entry(46), entry(46), entry(46), entry(46)];
    let marks = [Mark::Plain, Mark::Separator, Mark::Plain, Mark::Checked, Mark::Submenu, Mark::Plain];
    let pictures = pictures();
    assert_eq!(pictures.len(), 7);
    let shots: [(&[Row], &[Mark], Option<usize>); 7] = [
        (&plain, &plain_marks, None),
        (&plain, &plain_marks, Some(0)),
        (&marks_rows, &marks, None),
        (&marks_rows, &marks, Some(0)),
        (&marks_rows, &marks, Some(2)),
        (&marks_rows, &marks, Some(3)),
        (&marks_rows, &marks, Some(3)),
    ];
    for (number, ((rows, marks, selected), picture)) in shots.iter().zip(&pictures).enumerate() {
        assert_eq!(differences(rows, marks, *selected, picture), [], "{number} 枚目");
    }
}

#[test]
fn a_separator_is_never_selected() {
    let laid = layout(&[Row::Separator], Gutter::Plain).unwrap();
    assert_eq!(paint(&laid, &[Mark::Separator], Some(0)), None);
}

proptest! {
    /// どの並びと選び方でも、塗る所はウィンドウの中。
    #[test]
    fn every_fill_is_inside_the_window(marks in prop::collection::vec(prop_oneof![Just(Mark::Separator), Just(Mark::Plain), Just(Mark::Checked), Just(Mark::Submenu)], 1..8), names in 0..200i32, chosen in 0..8usize) {
        let rows: Vec<Row> = marks.iter().map(|mark| if *mark == Mark::Separator { Row::Separator } else { Row::Entry { name: names, accelerator: None } }).collect();
        let laid = layout(&rows, Gutter::Plain).unwrap();
        let selected = (marks.get(chosen).is_some_and(|mark| *mark != Mark::Separator)).then_some(chosen);
        for fill in paint(&laid, &marks, selected).unwrap() {
            prop_assert!(fill.at.left >= 0 && fill.at.top >= 0 && fill.at.right <= laid.size.width && fill.at.bottom <= laid.size.height);
            prop_assert!(fill.at.left < fill.at.right && fill.at.top < fill.at.bottom);
        }
    }
}
