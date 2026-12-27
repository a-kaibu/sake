//! 文章の字の性質と、割り付けと、字の寸法。

use proptest::prelude::*;
use sake_gdiplus_rules::decoration::{Metric, mark, settled_at};
use sake_gdiplus_rules::font::cells::Cells;
use sake_gdiplus_rules::format::{Format, Generic};
use sake_gdiplus_rules::ranges::Row;
use sake_gdiplus_rules::text::kinds::{Kind, traits_of};
use sake_gdiplus_rules::text::layout::{Asked, Dots, Fit, Letter, Role, Tabs, Trimming, arrange};
use sake_gdiplus_rules::text::measure::{Place, Ruler};
use sake_gdiplus_rules::text::scripts::{Kind as Writing, Script, script_of};
use sake_gdiplus_rules::text::spread::{Cell, Placed, Scale, Slack, inner, leading, settled};
use sake_vector::real::Real;

use super::{real, small};

fn letter() -> impl Strategy<Value = Letter> {
    (prop::sample::select(vec![Role::Ink(Kind::Letter), Role::Ink(Kind::Ideograph), Role::Ink(Kind::Closing), Role::Space, Role::Feed]), 0_i64..40).prop_map(|(role, width)| {
        let advance = if role == Role::Feed { 0 } else { width };
        Letter { role, advance, untracked: advance, separator: false }
    })
}

fn cells() -> impl Strategy<Value = Vec<Cell>> {
    let cell = (500_i64..3000, 1_i32..30, any::<bool>()).prop_map(|(nominal, step, blank)| Cell { nominal, untracked: nominal.saturating_sub(3), step, blank });
    prop::collection::vec(cell, 0..16)
}

fn ruler() -> impl Strategy<Value = Ruler> {
    (1_i32..200, any::<bool>()).prop_map(|(size, typographic)| Ruler { size: real(size), cells: Cells { em: 256, ascent: 220, descent: 36, line: 256 }, typographic })
}

fn place(rect: [i32; 4], line_align: u32) -> Place {
    Place { rect: rect.map(real), align: 0, line_align, clips: false }
}

proptest! {
    #[test]
    fn a_measured_letter_has_the_kind_of_its_block(letter in 0_u16..26, digit in 0_u16..10, kana in 0x3042_u16..0x3050) {
        for base in [0x41_u16, 0x61] {
            let unit = base.saturating_add(letter);
            prop_assert_eq!(traits_of(unit).and_then(|traits| traits.kind), Some(Kind::Letter));
            prop_assert_eq!(script_of(unit), Some(Script::Of(Writing::Latin)));
        }
        prop_assert_eq!(traits_of(digit.saturating_add(0x30)).and_then(|traits| traits.kind), Some(Kind::Digit));
        prop_assert_eq!(script_of(kana), Some(Script::Of(Writing::Hiragana)));
        prop_assert_eq!(script_of(0x20), Some(Script::Neutral));
    }

    #[test]
    fn a_letter_kept_off_a_line_start_is_not_split_from_a_word(unit: u16) {
        if let Some(kind) = traits_of(unit).and_then(|traits| traits.kind)
            && !kind.follows_blank()
        {
            prop_assert!(!Kind::Letter.splits(kind, false), "{:?}", kind);
        }
    }

    #[test]
    fn untrimmed_lines_hold_every_letter_in_order(letters in prop::collection::vec(letter(), 0..16), limit in prop::option::of(0_i64..120)) {
        let asked = Asked { limit, wraps: true, rows: None, trimming: Trimming::None, trailing: false, newline: 1, dots: Dots { pieces: 1, plain: 1, tracked: 1 }, tabs: Tabs::default() };
        let Ok((fit, shown)) = arrange(&letters, &asked) else {
            prop_assert!(false, "a plain text was declined");
            return Ok(());
        };
        prop_assert_eq!((fit.letters, fit.lines), (letters.len(), shown.len()));
        let mut at = 0;
        for line in shown {
            prop_assert_eq!(line.start, at);
            prop_assert!(line.start < line.end && line.width <= fit.width && !line.dotted);
            at = line.end;
        }
        prop_assert_eq!(at, letters.len());
    }

    #[test]
    fn a_smaller_text_still_sums(ruler in ruler(), dots in 1_i32..8, less in 1_i32..8) {
        prop_assert_eq!(ruler.sums(real(dots)), ruler.size.at_most(real(256) / real(dots)));
        if ruler.sums(real(dots)) {
            prop_assert!(ruler.sums(real(dots.min(less))));
        }
        prop_assert!(ruler.is_measurable());
        let flat = Ruler { size: Real::ZERO, ..ruler };
        prop_assert!(!flat.is_measurable());
    }

    #[test]
    fn an_em_of_units_is_the_size(ruler in ruler(), ems in small()) {
        prop_assert_eq!(ruler.world(ems.saturating_mul(256)), ruler.size * real(ems));
    }

    #[test]
    fn a_middle_line_is_lowered_by_half(ruler in ruler(), lines in 1_usize..8, height in 0_i32..500) {
        let lowered = |align| ruler.lowered(lines, place([0, 0, 100, height], align));
        prop_assert_eq!(lowered(0), Some(0));
        prop_assert!(lowered(2).is_some());
        prop_assert_eq!(lowered(1), lowered(2).and_then(|all| all.checked_div(2)));
    }

    #[test]
    fn a_box_grows_with_its_text(ruler in ruler(), at in (small(), small()), size in (0_i32..500, 0_i32..500), width in 0_i64..50_000, letters in 1_usize..9, lines in 1_usize..9) {
        let boxed = |fit| ruler.boxed(fit, place([at.0, at.1, size.0, size.1], 0));
        let fit = Fit { width, letters, lines };
        let (Some(one), Some(more), Some(none)) = (boxed(Some(fit)), boxed(Some(Fit { lines: lines.saturating_add(1), ..fit })), boxed(None)) else {
            prop_assert!(false, "a small text was declined");
            return Ok(());
        };
        prop_assert_eq!((one.letters, one.lines), (letters, lines));
        prop_assert_eq!((none.letters, none.lines), (0, 0));
        prop_assert!(Real::ZERO.at_most(one.bounds[2]) && one.bounds[3].below(more.bounds[3]));
        prop_assert!(none.bounds[2].is_zero() && none.bounds[3].is_zero());
        prop_assert_eq!([one.bounds[0], one.bounds[1]], one.corner);
    }

    #[test]
    fn blanks_around_a_run_do_not_change_what_is_missing(cells in cells(), around in cells(), em in 8_i32..64) {
        let scale = Scale { em: real(em) };
        let blanks: Vec<Cell> = around.into_iter().map(|cell| Cell { blank: true, ..cell }).collect();
        let padded: Vec<Cell> = blanks.iter().chain(&cells).chain(&blanks).copied().collect();
        prop_assert_eq!(scale.missing(&padded), scale.missing(&cells));
        let lead: i64 = blanks.iter().map(|cell| cell.untracked).sum();
        prop_assert_eq!(leading(&blanks), lead);
        if cells.first().is_none_or(|cell| !cell.blank) && !cells.is_empty() {
            prop_assert_eq!(leading(&padded), lead);
        }
    }

    #[test]
    fn a_fitted_run_changes_only_its_inside(cells in cells(), em in 8_i32..64, change in -3000_i64..3000) {
        let scale = Scale { em: real(em) };
        let (still, moved) = (scale.fit_laid(&cells, 0), scale.fit_laid(&cells, change));
        prop_assert_eq!((still.len(), moved.len()), (cells.len(), cells.len()));
        let inside = inner(&cells);
        for (at, (before, after)) in still.iter().zip(&moved).enumerate() {
            prop_assert!(inside.contains(&at) || before == after);
        }
        for (cell, width) in cells.iter().zip(&moved).take(inside.start) {
            prop_assert_eq!(cell.untracked, *width);
        }
    }

    #[test]
    fn a_middle_run_takes_what_is_missing(missing in -9000_i64..9000, tail in -500_i64..500, margin in 0_i64..700, lead in 0_i64..3000, align in 0_u32..3) {
        let slack = Slack { tail, margin, lead };
        prop_assert_eq!(settled(missing, slack, Placed { align, first: false, last: false }), (missing, 0));
        let (change, moved) = settled(missing, slack, Placed { align: 2, first: true, last: true });
        prop_assert_eq!(change.saturating_add(moved), missing);
        prop_assert!((margin.saturating_add(lead).saturating_neg()..=2048).contains(&moved));
        prop_assert_eq!(settled(missing, slack, Placed { align: 0, first: true, last: true }).1, 0);
    }

    #[test]
    fn a_range_edge_is_found_by_its_letter(edges in prop::collection::vec(small(), 1..8), start in 0_usize..8, at in 0_usize..20) {
        let edges: Vec<Real> = edges.into_iter().map(real).collect();
        let mut row = Row { start, edges: edges.clone(), top: Real::ZERO, bottom: Real::ONE };
        let wanted = edges.get(at.saturating_sub(start)).copied();
        prop_assert_eq!(row.edge_mut(at).map(|edge| *edge), wanted);
    }

    #[test]
    fn a_line_mark_turns_the_height_down(above: i16, thickness: i16, wanted: bool) {
        let mark = mark(wanted, Metric { above, thickness });
        prop_assert_eq!(mark.is_some(), wanted);
        prop_assert!(mark.is_none_or(|mark| mark.down.saturating_add(i32::from(above)) == 0 && mark.width == i32::from(thickness)));
    }

    #[test]
    fn a_position_settles_on_the_nearest_part(sixteenths in -10_000_i32..10_000, parts in 1_i32..17) {
        let value = real(sixteenths) / real(16);
        prop_assert_eq!(settled_at(value, 16), sixteenths);
        let off = settled_at(value, parts).saturating_mul(16).saturating_sub(sixteenths.saturating_mul(parts));
        prop_assert!(off.abs() <= 8);
    }

    #[test]
    fn a_shared_format_takes_stops_like_a_new_one(first in 0_i32..100, stops in prop::collection::vec(0_i32..100, 0..4)) {
        let (mut shared, mut fresh) = (Format::shared(Generic::Default), Format::new(0));
        let stops: Vec<Real> = stops.into_iter().map(real).collect();
        prop_assert_eq!(shared.set_stops(real(first), stops.clone()), fresh.set_stops(real(first), stops));
        prop_assert_eq!(&shared, &fresh);
        let typographic = Format::shared(Generic::Typographic);
        prop_assert!(typographic.typographic && !shared.typographic && typographic.trimming == 0);
    }
}
