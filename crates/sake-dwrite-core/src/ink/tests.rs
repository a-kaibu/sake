//! 描く位置の計算の試験。期待する値は Windows 実機の出力から写した。

use super::rules::{Part, Rule, averaged, strikethrough, underline};
use super::{Cell, Under, glyph_run, leftmost, lifted, slid, starts, tops, Width, is_bare, settled_scripts, spots};
use crate::scripts::script_of;
use crate::shaping::Drawn;
use proptest::prelude::*;

/// 数字は、改行やタブの後では後の字の用字系になり、前の字の用字系を引き継がない (guest/dwseams.golden の a#000a1#3042)。
#[test]
fn neutrals_do_not_reach_across_controls() {
    let (latin, kana) = (script_of(0x61), script_of(0x3042));
    assert_eq!(settled_scripts(&[0x61, 0x31, 0x3042]), [latin, latin, kana]);
    assert_eq!(settled_scripts(&[0x61, 0x0A, 0x31, 0x3042]), [latin, latin, kana, kana]);
    assert_eq!(settled_scripts(&[0x61, 0x0D, 0x0A, 0x0A]), [latin; 4]);
    assert_eq!(settled_scripts(&[0x31, 0x09, 0x61]), [None, None, latin]);
    assert_eq!(settled_scripts(&[]), []);
}

/// 右から並ぶまとまりは右の端、左から並ぶ一続きは左の端から並ぶ (guest/dwdrawn.golden の aligned 4: 箱の左 4、字の幅 40、後ろの空白 8)。
#[test]
fn turned_clusters_start_at_their_right() {
    assert_eq!(spots(&[Width { width: 8.0, turned: false }, Width { width: 32.0, turned: false }, Width { width: 8.0, turned: true }], 4.0, true), [12.0, 20.0, 12.0]);
    assert_eq!(spots(&[Width { width: 8.0, turned: true }, Width { width: 8.0, turned: true }, Width { width: 16.0, turned: false }], 0.0, true), [32.0, 24.0, 0.0]);
    assert_eq!(spots(&[Width { width: 8.0, turned: false }, Width { width: 16.0, turned: false }, Width { width: 8.0, turned: false }], 4.0, false), [4.0, 12.0, 28.0]);
    assert_eq!(spots(&[], 4.0, true), [0.0_f32; 0]);
}

#[test]
fn the_rules_follow_the_size() {
    // 単位 256 の書体。下線の位置 -25 (65511) は基線の下。
    let metrics = [256, 220, 36, 0, 180, 140, 65_511, 12, 70, 12];
    let (rule, height) = underline(&metrics, 16.0);
    assert_eq!((rule, height), (Rule { thickness: 0.75, offset: 1.5625 }, 11.25));
    assert_eq!(strikethrough(&metrics, 16.0), Rule { thickness: 0.75, offset: -4.375 });
}

fn width() -> impl Strategy<Value = Width> {
    (0_u8..100, any::<bool>()).prop_map(|(width, turned)| Width { width: f32::from(width), turned })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_clusters_tile_the_line(widths in proptest::collection::vec(width(), 0..16), left in 0_u8..100, backward in any::<bool>()) {
        let left = f32::from(left);
        let spots = spots(&widths, left, backward);
        prop_assert_eq!(spots.len(), widths.len());
        let mut covered: Vec<(f32, f32)> = widths.iter().zip(&spots).filter(|(one, _)| one.width > 0.0)
            .map(|(one, &at)| if backward && one.turned { (at - one.width, at) } else { (at, at + one.width) }).collect();
        covered.sort_by(|before, after| before.0.total_cmp(&after.0));
        let mut edge = left;
        for (from, to) in covered {
            prop_assert_eq!(from.to_bits(), edge.to_bits());
            edge = to;
        }
        prop_assert_eq!(edge, left + widths.iter().map(|one| one.width).sum::<f32>());
    }

    #[test]
    fn controls_start_the_scripts_again(before in proptest::collection::vec(0_u32..0x3100, 0..8), after in proptest::collection::vec(0x20_u32..0x7F, 0..8)) {
        let mut before = before;
        before.push(0x0A);
        let both: Vec<u32> = before.iter().chain(&after).copied().collect();
        let apart: Vec<_> = settled_scripts(&before).into_iter().chain(settled_scripts(&after)).collect();
        prop_assert_eq!(settled_scripts(&both), apart);
    }

    #[test]
    fn the_joined_rule_stays_between_its_parts(parts in proptest::collection::vec((1_u8..100, 1_u8..20, -20_i8..20, 0_u8..40), 1..8)) {
        let parts: Vec<Part> = parts.into_iter()
            .map(|(width, thickness, offset, height)| Part { width: f32::from(width), rule: Rule { thickness: f32::from(thickness), offset: f32::from(offset) }, height: f32::from(height) })
            .collect();
        let (rule, height) = averaged(&parts);
        let between = |value: f32, each: fn(&Part) -> f32| parts.iter().any(|part| each(part) <= value + 0.001) && parts.iter().any(|part| each(part) >= value - 0.001);
        prop_assert!(between(rule.thickness, |part| part.rule.thickness));
        prop_assert!(between(rule.offset, |part| part.rule.offset));
        prop_assert_eq!(Some(height), parts.iter().map(|part| part.height).reduce(f32::max));
    }

    #[test]
    fn the_rules_grow_with_the_size(metrics in proptest::array::uniform10(1_u16..2000), size in 1_u16..200) {
        let size = f32::from(size);
        let ((one, tall), (two, taller)) = (underline(&metrics, size), underline(&metrics, size * 2.0));
        prop_assert_eq!((two.thickness, two.offset, taller), (one.thickness * 2.0, one.offset * 2.0, tall * 2.0));
        let (one, two) = (strikethrough(&metrics, size), strikethrough(&metrics, size * 2.0));
        prop_assert_eq!((two.thickness, two.offset), (one.thickness * 2.0, one.offset * 2.0));
    }

    #[test]
    fn bare_characters_are_blank(point in prop_oneof![0_u32..0x3100, any::<u32>()]) {
        let blank = char::from_u32(point).is_some_and(|one| one.is_whitespace() || one == '\u{AD}' || one == '\u{200B}');
        prop_assert!(!is_bare(point) || blank);
    }

    #[test]
    fn the_starts_step_by_the_lengths(lengths in proptest::collection::vec(0_u16..9, 0..12)) {
        let made = starts(lengths.iter().copied());
        prop_assert_eq!(made.len(), lengths.len().strict_add(1));
        prop_assert_eq!(made.first(), Some(&0));
        let steps: Vec<usize> = made.windows(2).map(|pair| pair[1].strict_sub(pair[0])).collect();
        prop_assert_eq!(steps, lengths.iter().map(|length| usize::from(*length)).collect::<Vec<_>>());
    }

    #[test]
    fn the_tops_step_by_the_heights(top in 0_u16..100, heights in proptest::collection::vec(0_u16..100, 0..12)) {
        let made = tops(f32::from(top), heights.iter().map(|height| f32::from(*height)));
        let mut sum = u32::from(top);
        for (own, height) in made.iter().zip(&heights) {
            prop_assert_eq!(own.to_bits(), f32::from(u16::try_from(sum).unwrap()).to_bits());
            sum = sum.strict_add(u32::from(*height));
        }
        prop_assert_eq!(made.len(), heights.len());
    }

    #[test]
    fn a_baseline_point_adds_the_line_place_to_the_origin(x in 0_u16..1000, y in 0_u16..1000, left in 0_u16..1000, top in 0_u16..1000, baseline in 0_u16..1000) {
        let at = Under { left: f32::from(left), top: f32::from(top), baseline: f32::from(baseline) }.from([f32::from(x), f32::from(y)]);
        prop_assert_eq!(at.map(f32::to_bits), [f32::from(x.strict_add(left)), f32::from(y.strict_add(top).strict_add(baseline))].map(f32::to_bits));
        prop_assert_eq!(slid(at, f32::from(left)).map(f32::to_bits), [at[0] + f32::from(left), at[1]].map(f32::to_bits));
        prop_assert_eq!((lifted(at, f32::from(left)) + f32::from(left)).to_bits(), at[1].to_bits());
        prop_assert_eq!(leftmost(at, f32::from(left), false).to_bits(), at[0].to_bits());
        prop_assert_eq!((leftmost(at, f32::from(left), true) + f32::from(left)).to_bits(), at[0].to_bits());
    }
}

proptest::proptest! {
    #[test]
    fn runs_are_summed_one_by_one(widths in proptest::collection::vec((0..64_i16, proptest::prelude::any::<bool>()), 0..12), origin in -64..64_i16) {
        let steps: Vec<super::Step> = widths.iter().map(|&(width, starts)| super::Step { width: f32::from(width), starts }).collect();
        let found = super::stepped(&steps, super::Start { origin: f32::from(origin), left: 0.0 });
        // 整数の幅は、足す順で変わらない。
        let mut across = f32::from(origin);
        for (step, spot) in steps.iter().zip(&found) {
            proptest::prop_assert_eq!(spot.to_bits(), across.to_bits());
            across += step.width;
        }
        proptest::prop_assert_eq!(found.len(), steps.len());
    }
}

proptest! {
    /// まとまりの送りの和はその幅で、単位ごとの番号はまとまりの初めのグリフを指す。
    #[test]
    fn the_advances_of_a_cell_sum_to_its_width(cells in proptest::collection::vec((1..3_u16, 0..400_i16, -20..20_i16, proptest::collection::vec(0..400_i16, 1..4)), 0..6)) {
        let glyphs: Vec<Vec<Drawn>> = cells.iter().map(|cell| cell.3.iter().map(|advance| Drawn { glyph: 7, advance: f32::from(*advance) }).collect()).collect();
        let held: Vec<Cell<'_>> = cells.iter().zip(&glyphs).map(|((length, width, shift, _), drawn)| Cell { length: *length, width: f32::from(*width), shift: f32::from(*shift), drawn }).collect();
        let run = glyph_run(&held, false).unwrap();
        let mut at = 0_usize;
        let mut unit = 0_usize;
        for cell in &held {
            let advance: f32 = run.advances[at..at.strict_add(cell.drawn.len())].iter().sum();
            prop_assert_eq!(advance, cell.width);
            prop_assert_eq!(run.offsets[at], cell.shift);
            for _ in 0..cell.length {
                prop_assert_eq!(usize::from(run.clusters[unit]), at);
                unit = unit.strict_add(1);
            }
            at = at.strict_add(cell.drawn.len());
        }
        prop_assert_eq!(run.numbers.len(), at);
    }
}

