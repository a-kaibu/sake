//! 行分けと大きさと置き方の性質の試験。

use proptest::prelude::*;
use sake_raster::gdi::region::Area;

use super::{Advance, Align, Laid, Line, Lines, Measuring, Metrics, Piece, Refusal, Shape, TabStep, Underline, Tabs, pieces, placed};
use super::wrap::{Class, Glyph, class_of, rows, rows_within, wrapped};
use super::wrap::paragraph::{Height, Item, backgrounds, kept, paragraph};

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
            lines.put(Laid::Letter { letter, width, kern: 0 }).unwrap();
        }
        lines.put(Laid::Mark).unwrap();
        prop_assert_eq!(lines.put(Laid::Tab), Err(Refusal::UnmeasuredMark));
        lines.put(Laid::Letter { letter: marked, width, kern: 0 }).unwrap();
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
            lines.put(Laid::Letter { letter: 0x41, width, kern: 0 }).unwrap();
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

/// 幅と種類の決まった一つ分の並び。
fn items() -> impl Strategy<Value = Vec<Item>> {
    let letter = (1i32..16, prop_oneof![Just(0x41u16), Just(0x2E), Just(0x20), Just(0x3042)]).prop_filter_map("測った文字", |(width, letter)| Some(Item::Letter { letter, width, kern: 0, class: class_of(letter).ok()? }));
    proptest::collection::vec(prop_oneof![1 => Just(Item::Break), 8 => letter], 0..24)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 描く折り返しは幅を広げず、幅より広い行は塊一つ。
    #[test]
    fn drawing_keeps_the_width(glyphs in glyphs(), width in 1i32..120) {
        let step = TabStep::of(6).unwrap();
        let mut lines = Vec::new();
        rows_within(&glyphs, width, step, |head, count, across| {
            lines.push((head, count, across));
            Ok(())
        }).unwrap();
        for &(head, count, across) in &lines {
            let inner = glyphs.iter().skip(head).take(count).skip(1);
            prop_assert!(across <= width || inner.filter(|glyph| matches!(glyph, Glyph::Letter(_, super::wrap::Class::Wide))).count() == 0);
        }
    }

    /// 行の文字は並びの空白でない文字を順に全て持ち、行の幅は文字の幅の和。
    #[test]
    fn the_paragraph_keeps_the_letters(items in items(), width in 16i32..120) {
        let step = TabStep::of(6).unwrap();
        if let Ok(lines) = paragraph(&items, width, step) {
            let inked = |letters: &mut dyn Iterator<Item = u16>| letters.filter(|&letter| letter != 0x20).collect::<Vec<u16>>();
            let found = inked(&mut lines.iter().flat_map(|line| line.runs.iter()).flat_map(|run| run.letters.iter().copied()));
            let given = inked(&mut items.iter().filter_map(|item| match item {
                Item::Letter { letter, .. } => Some(*letter),
                Item::Break | Item::Tab | Item::Mark | Item::Gap => None,
            }));
            prop_assert_eq!(found, given);
            prop_assert!(lines.iter().all(|line| line.ink >= 0 && line.ink <= line.width));
        }
    }

    /// インクの幅は、終わりの空白を除いた文字の幅の和。
    #[test]
    fn trailing_spaces_are_not_ink(letters in proptest::collection::vec(prop_oneof![Just(0x41u16), Just(0x20)], 0..12), width in 1i32..20) {
        let mut lines = Lines::new(TabStep::of(5).unwrap());
        for &letter in &letters {
            lines.put(Laid::Letter { letter, width, kern: 0 }).unwrap();
        }
        let inked = letters.iter().rposition(|&letter| letter != 0x20).map_or(0, |last| last.saturating_add(1));
        let done = lines.finish().unwrap();
        prop_assert_eq!(done.first().map(|line| i64::from(line.ink)), Some(i64::from(width).saturating_mul(i64::try_from(inked).unwrap())));
    }

    /// 切る描き方は下より下から始まる行を数えず、切らなければ全て数える。
    #[test]
    fn the_room_keeps_the_rows_that_start_in_it(count in 0usize..40, bottom in 0i64..300, height in 1i64..40) {
        let room = Area { left: 0, top: 0, right: 10, bottom };
        prop_assert_eq!(kept(count, room, Height { height, clipped: false }), count);
        let taken = kept(count, room, Height { height, clipped: true });
        let fitting = usize::try_from(bottom.checked_div(height).unwrap()).unwrap().saturating_add(1);
        prop_assert_eq!(taken, count.min(fitting));
    }

    /// 背景は幅のある行ごとで、行の高さずつ下へ並ぶ。
    #[test]
    fn the_backgrounds_follow_the_lines(widths in proptest::collection::vec(0i32..50, 0..10), height in 1i64..40, flags in 0x44u32..0x47) {
        let align = Align::of(flags).unwrap();
        let room = Area { left: 3, top: 5, right: 99, bottom: 7 };
        let lines: Vec<Line> = widths.iter().map(|&width| Line { width, ..Line::default() }).collect();
        let found = backgrounds(&lines, room, align, height);
        prop_assert_eq!(found.len(), widths.iter().filter(|&&width| width > 0).count());
        for area in &found {
            let row = area.top.saturating_sub(5);
            prop_assert_eq!(row.checked_rem(height), Some(0));
            prop_assert_eq!(area.bottom, area.top.saturating_add(height));
        }
        for (area, &width) in found.iter().zip(widths.iter().filter(|&&width| width > 0)) {
            prop_assert_eq!((area.left, area.right.saturating_sub(area.left)), (align.start(room, i64::from(width)), i64::from(width)));
        }
    }
}

proptest! {
    #[test]
    fn a_bare_tab_has_no_width(flags: u32) {
        let tabs = Tabs::of(flags);
        prop_assert_eq!(tabs == Tabs::Expanded, flags & 0x40 != 0);
        prop_assert_eq!(Tabs::Bare.advance(), Advance::Letter(0));
        prop_assert_eq!(Tabs::Bare.glyph(), Glyph::Letter(0, Class::Blank));
        prop_assert_eq!(Tabs::Expanded.advance(), Advance::Tab);
        prop_assert_eq!(Tabs::Expanded.glyph(), Glyph::Tab);
    }
}
