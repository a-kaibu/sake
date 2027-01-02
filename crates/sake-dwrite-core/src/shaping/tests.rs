use sake_font::sysface::FontFile;
use crate::grains::Grain;
use crate::wrap::Role;
use super::{Edges, Em, Outline, ahead, drawn_units, follow, gathered, grains_within, reshaped, rise, spread, text_points, units_in};
use crate::grains::grains;
use crate::ink::is_bare;
use proptest::prelude::*;

/// 文字列の単位。代用対の片割れと改行とタブも混じる。
fn any_text() -> impl Strategy<Value = Vec<u16>> {
    proptest::collection::vec(prop_oneof![Just(0x61_u16), Just(0x20), Just(0x0A), Just(0x09), Just(0xD840), Just(0xDC00), Just(0x301)], 0..24)
}

proptest! {
    /// 上がりと下がりは大きさに比例し、行の間は上がりだけに入る。
    #[test]
    fn the_rise_grows_with_the_size(ascent in 0..4000_u16, descent in 0..4000_u16, between in 0..400_u16, doubled in 1..200_u16) {
        let metrics = [1000, ascent, descent, between, 0, 0, 0, 0, 0, 0];
        let size = f32::from(doubled);
        let (small, large) = (rise(metrics, size, true), rise(metrics, size * 2.0, true));
        prop_assert_eq!((large.ascent, large.descent), (small.ascent * 2.0, small.descent * 2.0));
        let flat = rise(metrics, size, false);
        prop_assert_eq!(flat.descent, small.descent);
        prop_assert!(flat.ascent <= small.ascent);
    }

    /// 太く模倣した送り幅は、模倣しないものより em の 1/50 (偶数へ丸めた単位) だけ広い。
    #[test]
    fn a_simulated_bold_is_wider(width in 0..4000_u16, fifties in 1..80_u16) {
        let unit = fifties.strict_mul(50);
        let size = f32::from(unit);
        let (plain, bold) = (Em { unit, bold: false }.advance(width, size, Outline::Inked), Em { unit, bold: true }.advance(width, size, Outline::Inked));
        prop_assert_eq!(plain, f32::from(width));
        prop_assert_eq!(bold - plain, f32::from(fifties));
        prop_assert_eq!(Em { unit, bold: true }.advance(width, size, Outline::Blank), plain);
    }

    /// 面積の無い箱は輪郭の無いグリフ。
    #[test]
    fn a_box_with_no_area_is_blank(x in -100_i16..100, y in -100_i16..100, wide in 1_i16..100) {
        prop_assert_eq!(Outline::of(Edges { left: x, bottom: y, right: x, top: y }), Outline::Blank);
        prop_assert_eq!(Outline::of(Edges { left: x, bottom: y, right: x.strict_add(wide), top: y }), Outline::Inked);
        prop_assert_eq!(Outline::of(Edges { left: x, bottom: y, right: x, top: y.strict_add(wide) }), Outline::Inked);
    }

    /// 前のグリフに入る文字は、その位置の文字を持つグリフにだけ足る。
    #[test]
    fn a_font_without_substitutions_keeps_one_character_per_glyph(glyphs in proptest::collection::vec(0..200_u16, 0..6)) {
        let bytes = sake_testkit::machine_font("msgothic.ttc").unwrap();
        let mut file = FontFile::parse(bytes).unwrap();
        file.faces.truncate(1);
        let run = reshaped(&file, 0, &glyphs, &[]).unwrap();
        prop_assert_eq!(run.iter().map(|glyph| glyph.points).sum::<usize>(), glyphs.len());
    }

    #[test]
    fn followers_join_the_glyph_that_holds_them(counts in proptest::collection::vec(1..4_usize, 0..6), followers in proptest::collection::vec(1..12_usize, 0..4)) {
        let mut made = counts.clone();
        follow(&mut made, &followers);
        let mut seen = 0_usize;
        for (before, after) in counts.iter().zip(&made) {
            let end = seen.strict_add(*before);
            prop_assert_eq!(*after, before.strict_add(followers.iter().filter(|at| seen < **at && **at <= end).count()));
            seen = end;
        }
    }

    /// 文字の並びは、代用対を一つにして単位を余さない。
    #[test]
    fn the_points_are_the_characters_of_the_text(text in any_text()) {
        let points = text_points(&text);
        let units: usize = points.iter().map(|point| if *point > 0xFFFF { 2 } else { 1 }).sum();
        prop_assert_eq!(units, text.len());
    }

    /// 字を描く続きは、字を描かない文字の直前で終わる。
    #[test]
    fn the_drawn_run_stops_at_a_bare_character(text in any_text()) {
        let stop = drawn_units(&text);
        prop_assert!(text_points(&text[..stop]).iter().all(|point| !is_bare(*point)));
        prop_assert!(text_points(&text[stop..]).first().is_none_or(|point| is_bare(*point)));
    }

    /// 間隔を足しても、左右のずれは幅の中で字を真ん中に置く。
    #[test]
    fn spacing_keeps_the_glyphs_centred(advance in 0..400_i16, leading in -20..20_i16, trailing in -20..20_i16, least in 0..400_i16, backward: bool) {
        let gaps = [leading, trailing, least].map(f32::from);
        let spread = spread(f32::from(advance), gaps, backward);
        let [leading, trailing, least] = gaps;
        let wide = f32::from(advance).max(least);
        let before = if backward { trailing } else { leading };
        prop_assert_eq!(spread.width, wide + leading + trailing);
        prop_assert_eq!(spread.shift - before, (wide - f32::from(advance)) / 2.0);
    }

    /// 範囲を覆うまとまりは、範囲の単位の数だけあり、その前では足りない。
    #[test]
    fn the_grains_of_a_range_cover_it(text in any_text(), cut in 0..24_usize) {
        let all = grains(&text, &[0]);
        prop_assert_eq!(usize::from(units_in(&all)), text.len());
        let end = cut.min(text.len());
        let count = grains_within(&all, 0..end);
        let covered = usize::from(units_in(all.get(..count).unwrap_or_default()));
        prop_assert!(covered >= end);
        prop_assert!(count == 0 || usize::from(units_in(all.get(..count.strict_sub(1)).unwrap_or_default())) < end);
    }

    #[test]
    fn the_character_ahead_stays_in_the_range(text in proptest::collection::vec(any::<u16>(), 0..12), first in 0_usize..14, end in 0_usize..14) {
        let Some(found) = ahead(&text, first..end) else {
            prop_assert!(first >= end || end > text.len());
            return Ok(());
        };
        prop_assert!(found.first == first && found.next > first && found.stop >= found.next && found.stop <= end);
        prop_assert_eq!(found.reached(found.next.strict_sub(first)), found.next);
    }

    #[test]
    fn gathered_runs_meet_at_the_grain_edges(sizes in proptest::collection::vec(1_usize..4, 0..8), cuts in proptest::collection::vec(0_usize..4, 0..24)) {
        let grains: Vec<Grain> = sizes.iter().map(|size| Grain { points: vec![0x61; *size], length: 1, role: Role::Plain, wraps: false, settled: true }).collect();
        let total: usize = sizes.iter().sum();
        let mut left = total;
        let mut counts = Vec::new();
        for cut in cuts {
            let taken = cut.min(left);
            left = left.strict_sub(taken);
            counts.push(taken);
        }
        counts.push(left);
        let made = gathered(&grains, &counts);
        prop_assert!(made.first().is_none_or(|first| first.grains.start == 0 && first.glyphs.start == 0));
        prop_assert!(made.windows(2).all(|pair| pair.first().map(|one| (one.grains.end, one.glyphs.end)) == pair.last().map(|one| (one.grains.start, one.glyphs.start))));
        prop_assert!(made.last().is_none_or(|last| last.grains.end == grains.len() && last.glyphs.end == counts.len()));
        for one in &made {
            let points: usize = sizes.get(one.grains.clone()).map_or(0, |held| held.iter().sum());
            let glyphs: usize = counts.get(one.glyphs.clone()).map_or(0, |held| held.iter().sum());
            prop_assert_eq!(points, glyphs);
        }
    }
}
