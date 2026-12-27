//! 行分けと大きさと置き方の性質の試験。

use proptest::prelude::*;
use sake_raster::gdi::region::Area;

use super::{Advance, Align, Laid, Lines, Measuring, Metrics, Piece, Refusal, Shape, TabStep, Underline, pieces, placed};
use super::wrap::{Glyph, class_of, rows, wrapped};

/// 区切りと印の多い文字の並び。
fn text() -> impl Strategy<Value = Vec<u16>> {
    proptest::collection::vec(prop_oneof![Just(0x0Du16), Just(0x0A), Just(0x09), Just(0x26), Just(0x20), 0x41u16..0x5B], 0..24)
}

/// 幅の決まった一つ分の並び。
fn advances() -> impl Strategy<Value = Vec<Advance>> {
    proptest::collection::vec(prop_oneof![Just(Advance::Break), Just(Advance::Tab), Just(Advance::Mark), (0i32..20).prop_map(Advance::Letter)], 0..24)
}

/// 折り返す並び。
fn glyphs() -> impl Strategy<Value = Vec<Glyph>> {
    let letter = (1i32..16, prop_oneof![Just(0x41u16), Just(0x2E), Just(0x3042), Just(0x3002)]).prop_filter_map("測った文字", |(width, letter)| Some(Glyph::Letter(width, class_of(letter).ok()?)));
    proptest::collection::vec(prop_oneof![1 => Just(Glyph::Break), 6 => letter], 0..24)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 一つ分は並びを残さず分け、`marks` で無ければ印は出ない。
    #[test]
    fn the_pieces_cover_the_text(text in text(), marks in any::<bool>()) {
        let found: Vec<Piece> = pieces(&text, marks).collect();
        prop_assert!(found.len() <= text.len());
        prop_assert_eq!(found.is_empty(), text.is_empty());
        if !marks {
            prop_assert!(!found.contains(&Piece::Mark));
        }
    }

    /// タブの間隔は平均の文字の幅の 8 倍で、行き先はその倍数。
    #[test]
    fn the_tab_step_is_eight_letters(average in 1i32..1000, at in 0i32..100_000) {
        let next = TabStep::of(average).and_then(|step| step.after(at)).unwrap();
        let step = average.saturating_mul(8);
        prop_assert!(next > at && next <= at.saturating_add(step));
        prop_assert_eq!(next.checked_rem(step), Some(0));
        prop_assert_eq!(TabStep::of(i32::MAX), None);
    }

    /// 高さは行の数 × 一行の高さ、幅は行ごとの幅の一番大きいもの。
    #[test]
    fn measuring_takes_the_longest_line(items in advances()) {
        let step = TabStep::of(5).unwrap();
        let mut measuring = Measuring::new(13, step);
        let (mut widths, mut across) = (vec![0i32], 0i32);
        for item in &items {
            measuring.put(*item).unwrap();
            across = match item {
                Advance::Break => {
                    widths.push(0);
                    0
                }
                Advance::Tab => step.after(across).unwrap(),
                Advance::Mark => across,
                Advance::Letter(width) => across.saturating_add(*width),
            };
            if let Some(last) = widths.last_mut() {
                *last = across;
            }
        }
        let found = measuring.found();
        prop_assert_eq!(found.height, i32::try_from(widths.len()).unwrap().saturating_mul(13));
        prop_assert!(widths.iter().all(|width| *width <= found.width));
        prop_assert_eq!(found.drawn, items.iter().any(|item| *item != Advance::Break));
    }

    /// 行に分けても文字は順のまま残り、下線は印の次の文字の下。
    #[test]
    fn the_lines_keep_the_letters_and_the_underline(before in proptest::collection::vec(0x41u16..0x5B, 0..6), marked in 0x41u16..0x5B, width in 1i32..20) {
        let mut lines = Lines::new(TabStep::of(5).unwrap());
        for &letter in &before {
            lines.put(Laid::Letter { letter, width }).unwrap();
        }
        lines.put(Laid::Mark).unwrap();
        prop_assert_eq!(lines.put(Laid::Tab), Err(Refusal::UnmeasuredMark));
        lines.put(Laid::Letter { letter: marked, width }).unwrap();
        lines.put(Laid::Break).unwrap();
        prop_assert_eq!(lines.put(Laid::Mark), Err(Refusal::UnmeasuredMark));
        let done = lines.finish().unwrap();
        prop_assert_eq!(done.len(), 2);
        let first = done.first().unwrap();
        let letters: Vec<u16> = first.runs.iter().flat_map(|run| run.letters.iter().copied()).collect();
        prop_assert_eq!(letters, before.iter().copied().chain([marked]).collect::<Vec<_>>());
        let at = i64::try_from(before.len()).unwrap().saturating_mul(i64::from(width));
        prop_assert_eq!(first.mark, Some(Underline { at, width: i64::from(width) }));
        let mut open = Lines::new(TabStep::of(5).unwrap());
        open.put(Laid::Mark).unwrap();
        prop_assert_eq!(open.finish(), Err(Refusal::UnmeasuredMark));
    }

    /// 行は高さずつ下がり、文字は揃え方の位置から、下線は基線の一行下。
    #[test]
    fn the_caption_places_each_line(flags in 0x44u32..0x47, count in 1usize..5, width in 1i32..50, height in 8i64..30) {
        let align = Align::of(flags).unwrap();
        let mut lines = Lines::new(TabStep::of(5).unwrap());
        for at in 0..count {
            if at > 0 {
                lines.put(Laid::Break).unwrap();
            }
            lines.put(Laid::Letter { letter: 0x41, width }).unwrap();
        }
        let done = lines.finish().unwrap();
        let room = Area { left: 10, top: 20, right: 210, bottom: 400 };
        let shapes = placed(&done, room, align, Metrics { height, ascent: 9 });
        let tops: Vec<i64> = shapes.iter().filter_map(|shape| match shape {
            Shape::Text { at, .. } => Some(at.y),
            Shape::Underline(_) => None,
        }).collect();
        let want: Vec<i64> = (0..count).map(|at| 20i64.saturating_add(height.saturating_mul(i64::try_from(at).unwrap()))).collect();
        prop_assert_eq!(tops, want);
        for shape in &shapes {
            match shape {
                Shape::Text { at, .. } => prop_assert_eq!(at.x, align.start(room, i64::from(width))),
                Shape::Underline(area) => prop_assert_eq!(area.bottom.saturating_sub(area.top), 1),
            }
        }
    }

    /// 長方形は左上をそのままに大きさの分だけ右下へ伸びる。
    #[test]
    fn the_measured_rect_has_the_size(x in any::<i32>(), y in any::<i32>(), width in any::<i32>(), height in any::<i32>()) {
        let found = crate::insets::wrapped(sake_geom::Point { x, y }, sake_geom::Size { width, height });
        prop_assert_eq!((found.left, found.top, found.right.wrapping_sub(x), found.bottom.wrapping_sub(y)), (x, y, width, height));
    }

    /// 折り返した行は、並びの一つ分を順に、重ならずに取り、行の数と一番長い幅が大きさになる。
    #[test]
    fn wrapping_keeps_every_glyph(glyphs in glyphs(), width in 1i32..120) {
        let step = TabStep::of(6).unwrap();
        let mut lines = Vec::new();
        rows(&glyphs, width, step, |head, count, across| {
            lines.push((head, count, across));
            Ok(())
        }).unwrap();
        let mut next = 0usize;
        for &(head, count, _) in &lines {
            prop_assert!(head >= next);
            next = head.saturating_add(count);
        }
        prop_assert!(next <= glyphs.len());
        let found = wrapped(&glyphs, width, step).unwrap();
        prop_assert_eq!(found.lines, i32::try_from(lines.len()).unwrap());
        prop_assert_eq!(Some(found.width), lines.iter().map(|line| line.2).max());
    }
}
