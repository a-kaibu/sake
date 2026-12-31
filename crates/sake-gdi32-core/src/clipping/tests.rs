//! クリップ領域の関数の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::canvas::fake::Fake;

const DC: u32 = 5;
const AT: u32 = 0x1000;
const BITMAP: Hgdi = Hgdi(7);
const SIDE: i32 = 8;

/// 8x8 のビットマップを選んだ DC と、空の領域一つ。
fn canvas() -> (Fake, Hrgn) {
    let mut canvas = Fake::default();
    canvas.memory_dc((Hgdi(DC), BITMAP), 8);
    let region = canvas.add_region(Region::rect(Area { left: 0, top: 0, right: 0, bottom: 0 }).into()).expect("領域");
    (canvas, Hrgn(region.0))
}

fn memory() -> BTreeMap<u32, u8> {
    (AT..AT.saturating_add(16)).map(|at| (at, 0)).collect()
}

fn lent<'a>(table: &'a mut Fake, memory: &'a mut BTreeMap<u32, u8>) -> Clipping<'a> {
    Clipping { table, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}

fn inside(point: i32, low: i32, high: i32) -> bool {
    let (low, high) = (low.min(high).max(0), low.max(high).min(SIDE));
    point >= low && point < high
}

fn corner() -> impl Strategy<Value = i32> {
    -4..12_i32
}

proptest! {
    #[test]
    fn a_point_is_visible_inside_the_intersected_rect(left in corner(), top in corner(), right in corner(), bottom in corner(), x in corner(), y in corner()) {
        let (mut table, _) = canvas();
        let mut bytes = memory();
        let clip = (Hdc(DC), Coord(left), Coord(top), Coord(right), Coord(bottom));
        prop_assert!(intersect_clip_rect(lent(&mut table, &mut bytes), clip).is_ok());
        let got = pt_visible(lent(&mut table, &mut bytes), (Hdc(DC), Coord(x), Coord(y))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(u32::from(inside(x, left, right) && inside(y, top, bottom))));
    }

    #[test]
    fn excluded_points_are_hidden(left in corner(), top in corner(), right in corner(), bottom in corner(), x in 0..SIDE, y in 0..SIDE) {
        let (mut table, _) = canvas();
        let mut bytes = memory();
        let cut = (Hdc(DC), Coord(left), Coord(top), Coord(right), Coord(bottom));
        prop_assert!(exclude_clip_rect(lent(&mut table, &mut bytes), cut).is_ok());
        let got = pt_visible(lent(&mut table, &mut bytes), (Hdc(DC), Coord(x), Coord(y))).map(|answer| answer.value);
        let hidden = x >= left.min(right) && x < left.max(right) && y >= top.min(bottom) && y < top.max(bottom);
        prop_assert_eq!(got, Ok(u32::from(!hidden)));
    }

    #[test]
    fn the_clip_box_follows_an_offset(dx in corner(), dy in corner()) {
        let (mut table, region) = canvas();
        let mut bytes = memory();
        let half = (Hdc(DC), Coord(0), Coord(0), Coord(4), Coord(4));
        prop_assert!(intersect_clip_rect(lent(&mut table, &mut bytes), half).is_ok());
        prop_assert!(offset_clip_rgn(lent(&mut table, &mut bytes), (Hdc(DC), Coord(dx), Coord(dy))).is_ok());
        prop_assert_eq!(get_clip_rgn(lent(&mut table, &mut bytes), (Hdc(DC), region)).map(|answer| answer.value), Ok(1));
        prop_assert!(get_clip_box(lent(&mut table, &mut bytes), (Hdc(DC), Va::new(AT))).is_ok());
        let words: Vec<i32> = bytes.values().copied().collect::<Vec<_>>().as_chunks::<4>().0.iter().map(|word| i32::from_le_bytes(*word)).collect();
        let (left, top, right, bottom) = (dx.max(0), dy.max(0), dx.saturating_add(4).min(SIDE), dy.saturating_add(4).min(SIDE));
        let want = if left < right && top < bottom { vec![left, top, right, bottom] } else { vec![0; 4] };
        prop_assert_eq!(words, want);
    }

    #[test]
    fn a_combined_region_covers_what_it_says(x in 0..SIDE, y in 0..SIDE, side in corner()) {
        let (mut table, _) = canvas();
        let mut bytes = memory();
        let left = Region::rect(Area { left: 0, top: 0, right: i64::from(side.max(0)), bottom: i64::from(SIDE) });
        prop_assert!(combine_clip(&mut table, (Hdc(DC), Mode::Copy), left.into()).is_ok());
        let got = pt_visible(lent(&mut table, &mut bytes), (Hdc(DC), Coord(x), Coord(y))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(u32::from(x < side)));
    }

    #[test]
    fn a_selected_region_is_the_clip(mode in 0_u32..7, other in any::<u32>()) {
        let (mut table, region) = canvas();
        let mut bytes = memory();
        let cleared = select_clip_rgn(lent(&mut table, &mut bytes), (Hdc(DC), Hrgn(0))).map(|answer| answer.value);
        prop_assert_eq!(cleared, Ok(SIMPLEREGION));
        let chosen = ext_select_clip_rgn(lent(&mut table, &mut bytes), (Hdc(DC), region, Number(mode))).map(|answer| answer.value);
        prop_assert!(chosen.is_ok());
        prop_assume!(other != DC);
        let got = select_clip_rgn(lent(&mut table, &mut bytes), (Hdc(other), region));
        prop_assert_eq!(got, Err(Halt::Refused(Gdi32Case::NotDc.into())));
    }

    #[test]
    fn a_rect_is_visible_when_it_touches_the_surface(left in corner(), top in corner()) {
        let (mut table, _) = canvas();
        let rect = [left, top, left.saturating_add(2), top.saturating_add(2)];
        let mut bytes: BTreeMap<u32, u8> = (AT..).zip(rect.iter().flat_map(|word| word.to_le_bytes())).collect();
        let got = rect_visible(lent(&mut table, &mut bytes), (Hdc(DC), Va::new(AT))).map(|answer| answer.value);
        prop_assert_eq!(got, Ok(u32::from(left < SIDE && top < SIDE && left > -2 && top > -2)));
    }

    /// meta と clip の両方の中だけが見え、SetMetaRgn は見える所を変えない。
    #[test]
    fn a_selected_region_is_inside_both(first in (corner(), corner(), corner(), corner()), second in (corner(), corner(), corner(), corner()), x in 0..SIDE, y in 0..SIDE) {
        let (mut table, region) = canvas();
        let mut bytes = memory();
        let clip = |(left, top, right, bottom): (i32, i32, i32, i32)| (Hdc(DC), Coord(left), Coord(top), Coord(right), Coord(bottom));
        prop_assert!(intersect_clip_rect(lent(&mut table, &mut bytes), clip(first)).is_ok());
        prop_assert!(set_meta_rgn(lent(&mut table, &mut bytes), (Hdc(DC),)).is_ok());
        prop_assert!(intersect_clip_rect(lent(&mut table, &mut bytes), clip(second)).is_ok());
        let both = inside(x, first.0, first.2) && inside(y, first.1, first.3) && inside(x, second.0, second.2) && inside(y, second.1, second.3);
        let visible = |table: &mut Fake, bytes: &mut BTreeMap<u32, u8>| pt_visible(lent(table, bytes), (Hdc(DC), Coord(x), Coord(y))).map(|answer| answer.value);
        prop_assert_eq!(visible(&mut table, &mut bytes), Ok(u32::from(both)));
        prop_assert!(set_meta_rgn(lent(&mut table, &mut bytes), (Hdc(DC),)).is_ok());
        prop_assert_eq!(visible(&mut table, &mut bytes), Ok(u32::from(both)));
        prop_assert_eq!(get_meta_rgn(lent(&mut table, &mut bytes), (Hdc(DC), region)).map(|answer| answer.value), Ok(1));
        prop_assert_eq!(get_random_rgn(lent(&mut table, &mut bytes), (Hdc(DC), region, Number(1))).map(|answer| answer.value), Ok(0));
    }
}
