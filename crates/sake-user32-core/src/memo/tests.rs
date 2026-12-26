//! 複数行の入力欄の並べ方の性質の試験。

use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};
use sake_raster::gdi::region::Area;

use super::{CELL, LINE_END, Line, Sheet, highlight, inside, lines};

/// 一つの行の文字 (制御でない文字) と幅。
fn row() -> impl Strategy<Value = Vec<(u16, i32)>> {
    proptest::collection::vec((0x20u16..0x3100, 0i32..20), 0..8)
}

/// CR LF で区切った行を持つ欄。CR と LF の幅は使わないので 0。
fn sheet() -> impl Strategy<Value = (Vec<Vec<(u16, i32)>>, Sheet)> {
    proptest::collection::vec(row(), 1..6).prop_map(|rows| {
        let (mut letters, mut widths) = (Vec::new(), Vec::new());
        for (number, row) in rows.iter().enumerate() {
            if number > 0 {
                letters.extend(LINE_END);
                widths.extend([0, 0]);
            }
            for (letter, width) in row {
                letters.push(*letter);
                widths.push(*width);
            }
        }
        let lines = lines(&letters).unwrap_or_default();
        (rows, Sheet { letters, widths, lines })
    })
}

/// CR LF ごとに行が終わり、終わりの CR LF の後には何も無い行がある。CR だけか LF だけの文字は断る。
#[test]
fn lines_end_at_every_pair() {
    let of = |text: &str| lines(&text.encode_utf16().collect::<Vec<_>>());
    assert_eq!(of(""), Some(vec![Line { head: 0, count: 0 }]));
    assert_eq!(of("ab\r\n\r\nc"), Some(vec![Line { head: 0, count: 2 }, Line { head: 4, count: 0 }, Line { head: 6, count: 1 }]));
    assert_eq!(of("ab\r\n"), Some(vec![Line { head: 0, count: 2 }, Line { head: 4, count: 0 }]));
    for refused in ["a\rb", "a\nb", "a\tb", "\n\r"] {
        assert_eq!(of(refused), None);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 行を CR LF でつなぐと元の文字になる。
    #[test]
    fn lines_join_back_to_the_letters((rows, sheet) in sheet()) {
        prop_assert_eq!(sheet.lines.len(), rows.len());
        let parts: Option<Vec<&[u16]>> = sheet.lines.iter().map(|line| sheet.letters.get(line.head..line.end()?)).collect();
        prop_assert_eq!(parts.map(|parts| parts.join(&LINE_END[..])), Some(sheet.letters.clone()));
    }

    /// 行の始めから終わりまでの位置はその行にあり、左端は手前の文字の幅の和で、升は左の余白の 1 右から並ぶ。
    #[test]
    fn every_position_is_placed((rows, sheet) in sheet(), margins in any::<u32>()) {
        let left = i32::try_from(margins & 0xFFFF).map(|margin| margin.saturating_add(1));
        for (number, (line, row)) in sheet.lines.iter().zip(&rows).enumerate() {
            prop_assert_eq!(line.end(), line.head.checked_add(row.len()));
            let mut across = 0;
            for offset in 0..=row.len() {
                let at = line.head.saturating_add(offset);
                prop_assert_eq!(sheet.line_at(at), number);
                prop_assert_eq!(sheet.left_of(at), Some(across));
                let top = i32::try_from(number).map(|number| number.saturating_mul(CELL).saturating_add(1));
                prop_assert_eq!(sheet.spot(margins, at), left.ok().zip(top.ok()).map(|(left, y)| Point { x: left.saturating_add(across), y }));
                across = row.get(offset).map_or(across, |(_, width)| across.saturating_add(*width));
            }
        }
        prop_assert_eq!(sheet.line_at(usize::MAX), rows.len().saturating_sub(1));
        prop_assert_eq!(sheet.left_of(usize::MAX), None);
    }

    /// 横の棒は一番長い行の幅まで、縦の棒は最後の行の番号まで。
    #[test]
    fn the_bars_cover_the_widest_line_and_every_line((rows, sheet) in sheet()) {
        let widest: i32 = rows.iter().map(|row| row.iter().map(|(_, width)| *width).sum()).max().unwrap_or(0);
        prop_assert_eq!(sheet.widest(), Some(widest));
        let ranges = sheet.extents().map(|ranges| ranges.map(|range| (range.max, range.page)));
        let (across, down) = (u32::try_from(widest), u32::try_from(rows.len().saturating_sub(1)));
        prop_assert_eq!(ranges, across.ok().zip(down.ok()).map(|(across, down)| [(across, across.saturating_add(1)), (down, down.saturating_add(1))]));
    }

    /// 文字が入るのは、長方形が一番長い行の幅と、行の数の升の高さ以上の時だけ。
    #[test]
    fn the_text_fits_only_within_the_format((rows, sheet) in sheet(), left in -40i32..40, top in -40i32..40, width in -5i32..200, height in -5i32..90) {
        let widest: i32 = rows.iter().map(|row| row.iter().map(|(_, width)| *width).sum()).max().unwrap_or(0);
        let tall = i32::try_from(rows.len()).map(|rows| rows.saturating_mul(CELL));
        prop_assert_eq!(sheet.fits(Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }), tall.ok().map(|tall| widest <= width && tall <= height));
    }

    /// 内側は四辺とも 1 内側。
    #[test]
    fn the_inside_is_one_within_every_edge(width in 0i64..100_000, height in 0i64..100_000) {
        prop_assert_eq!(inside(Size { width, height }), Area { left: 1, top: 1, right: width.saturating_sub(1), bottom: height.saturating_sub(1) });
    }

    /// 塗りは行の升の高さで、行の終わりの 1 右まで。
    #[test]
    fn the_highlight_reaches_one_past_the_end(x in any::<i32>(), y in any::<i32>(), end in any::<i32>()) {
        let want = Area { left: i64::from(x), top: i64::from(y), right: i64::from(end).saturating_add(1), bottom: i64::from(y).saturating_add(i64::from(CELL)) };
        prop_assert_eq!(highlight(Point { x, y }, Point { x: end, y }), want);
    }
}
