//! 領域の関数が、同じ形を作る道どうしと、調べる答えで合うか。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::gdi::map::Bits;
use sake_raster::gdi::region::Held;
use sake_winapi::args::{Coord, DataLength, Extent, Hrgn, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Regions;
use super::make::*;
use super::query::*;
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

/// 1 から番号を振る表。
#[derive(Default)]
struct Kept(Vec<Held>);

impl Regions for Kept {
    fn region(&self, handle: Hgdi) -> Option<&Held> {
        self.0.get(usize::try_from(handle.0.checked_sub(1)?).ok()?)
    }

    fn region_mut(&mut self, handle: Hgdi) -> Option<&mut Held> {
        self.0.get_mut(usize::try_from(handle.0.checked_sub(1)?).ok()?)
    }

    fn add_region(&mut self, region: Held) -> Option<Hgdi> {
        self.0.push(region);
        u32::try_from(self.0.len()).ok().map(Hgdi)
    }
}

/// 引数の番地。
const AT: Va = Va::new(0x1000);
/// 答えの番地。
const OUT: Va = Va::new(0x2000);

/// `words` を [`AT`] に置き、[`OUT`] に書けるメモリ。
fn memory(words: &[i32]) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (AT.get()..).zip(words.iter().flat_map(|word| word.to_le_bytes())).collect();
    memory.extend((OUT.get()..OUT.get().wrapping_add(256)).map(|at| (at, 0)));
    memory
}

/// `run` をメモリ `words` で呼ぶ。
fn with(regions: &mut Kept, words: &[i32], run: impl FnOnce(Shaping<'_>) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
    let mut memory = memory(words);
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    run(Shaping { regions, guest: Guest::new(&mut memory, process), bits: Bits::Wide })
}

/// x64 のプログラムが調べる表。
fn wide(regions: &mut Kept) -> Asking<'_> {
    Asking { regions, bits: Bits::Wide }
}

/// 矩形の領域を作った表。
fn boxes(all: &[[i32; 4]]) -> Kept {
    let mut kept = Kept::default();
    for &[l, t, r, b] in all {
        create_rect_rgn(&mut kept, (Coord(l), Coord(t), Coord(r), Coord(b))).expect("作る");
    }
    kept
}

fn corner() -> impl Strategy<Value = [i32; 4]> {
    [-40i32..40, -40i32..40, -40i32..40, -40i32..40]
}

proptest! {
    /// RectInRegion の NULL の RECT は access violation、NULL のハンドルは ERROR_INVALID_HANDLE。
    #[test]
    fn null_arguments_fail_as_measured(area in corner(), x in -40i32..40) {
        let mut kept = boxes(&[area]);
        let fault = with(&mut kept, &[], |state| rect_in_region(state, (Hrgn(1), Va::new(0))));
        prop_assert!(matches!(fault, Err(Halt::Fault(_))));
        for (bits, error) in [(Bits::Wide, Answer::fail(WinError::INVALID_HANDLE, 0)), (Bits::Narrow, Answer::new(0))] {
            prop_assert_eq!(pt_in_region(Asking { regions: &mut kept, bits }, (Hrgn(0), Coord(x), Coord(x))), Ok(error));
            prop_assert_eq!(combine_rgn(Asking { regions: &mut kept, bits }, (Hrgn(1), Hrgn(0), Hrgn(1), Number(2))), Ok(error));
        }
    }

    /// 矩形の番地で作る領域 (create_rect_rgn_indirect) と座標で作る領域 (create_rect_rgn) と set_rect_rgn は同じ形。
    /// 楕円の二つの道 (create_elliptic_rgn と create_elliptic_rgn_indirect) も同じ形で、equal_rgn がそう答える。
    #[test]
    fn two_ways_make_the_same_region(area in corner()) {
        let [l, t, r, b] = area;
        let mut kept = boxes(&[area, [0, 0, 1, 1]]);
        prop_assert!(with(&mut kept, &area, |state| create_rect_rgn_indirect(state, (AT,))).is_ok());
        prop_assert_eq!(set_rect_rgn(&mut kept, (Hrgn(2), Coord(l), Coord(t), Coord(r), Coord(b))), Ok(Answer::new(1)));
        for other in [2, 3] {
            prop_assert_eq!(equal_rgn(&mut kept, (Hrgn(1), Hrgn(other))), Ok(Answer::new(1)));
        }
        prop_assert!(create_elliptic_rgn(&mut kept, (Coord(l), Coord(t), Coord(r), Coord(b))).is_ok());
        prop_assert!(with(&mut kept, &area, |state| create_elliptic_rgn_indirect(state, (AT,))).is_ok());
        prop_assert_eq!(equal_rgn(&mut kept, (Hrgn(4), Hrgn(5))), Ok(Answer::new(1)));
    }

    /// 合わせた領域に入る点 (pt_in_region) は、元の領域の和・積・差・対称差のとおり (combine_rgn)。
    #[test]
    fn combined_regions_hold_the_right_points(first in corner(), second in corner(), mode in 1u32..5, x in -40i32..40, y in -40i32..40) {
        let mut kept = boxes(&[first, second, [0, 0, 0, 0]]);
        prop_assert!(combine_rgn(wide(&mut kept), (Hrgn(3), Hrgn(1), Hrgn(2), Number(mode))).is_ok());
        let inside = |kept: &mut Kept, region| pt_in_region(wide(kept), (Hrgn(region), Coord(x), Coord(y))) == Ok(Answer::new(1));
        let (a, b) = (inside(&mut kept, 1), inside(&mut kept, 2));
        let expected = match mode { 1 => a && b, 2 => a || b, 3 => a != b, _ => a && !b };
        prop_assert_eq!(inside(&mut kept, 3), expected);
    }

    /// offset_rgn は点の当たりをずらすだけで、rect_in_region は重なる点のある矩形で真。
    #[test]
    fn offsets_move_the_points(area in corner(), dx in -20i32..20, dy in -20i32..20, x in -40i32..40, y in -40i32..40) {
        let mut kept = boxes(&[area]);
        let before = pt_in_region(wide(&mut kept), (Hrgn(1), Coord(x), Coord(y)));
        prop_assert!(offset_rgn(&mut kept, (Hrgn(1), Coord(dx), Coord(dy))).is_ok());
        prop_assert_eq!(pt_in_region(wide(&mut kept), (Hrgn(1), Coord(x.wrapping_add(dx)), Coord(y.wrapping_add(dy)))), before);
        let hit = with(&mut kept, &[x.wrapping_add(dx), y.wrapping_add(dy), x.wrapping_add(dx).wrapping_add(1), y.wrapping_add(dy).wrapping_add(1)], |state| rect_in_region(state, (Hrgn(1), AT)));
        prop_assert_eq!(hit, before);
    }

    /// get_region_data が書く RGNDATA を ext_create_region に渡すと同じ領域になり、get_rgn_box の答えは複雑さ。
    #[test]
    fn region_data_round_trips(first in corner(), second in corner()) {
        let mut kept = boxes(&[first, second, [0, 0, 0, 0]]);
        prop_assert!(combine_rgn(wide(&mut kept), (Hrgn(3), Hrgn(1), Hrgn(2), Number(2))).is_ok());
        let needed = with(&mut kept, &[], |state| get_region_data(state, (Hrgn(3), DataLength(0), OUT))).expect("大きさ");
        let mut memory = memory(&[]);
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let written = get_region_data(Shaping { regions: &mut kept, guest: Guest::new(&mut memory, process), bits: Bits::Wide }, (Hrgn(3), DataLength(256), OUT));
        prop_assert_eq!(written, Ok(needed));
        let again = ext_create_region(Shaping { regions: &mut kept, guest: Guest::new(&mut memory, process), bits: Bits::Wide }, (Va::new(0), DataLength(256), OUT));
        prop_assert_eq!(again, Ok(Answer::new(4)));
        prop_assert_eq!(equal_rgn(&mut kept, (Hrgn(3), Hrgn(4))), Ok(Answer::new(1)));
        let boxed = with(&mut kept, &[], |state| get_rgn_box(state, (Hrgn(3), OUT))).expect("囲む矩形");
        prop_assert!([Answer::new(1), Answer::new(2), Answer::new(3)].contains(&boxed));
    }

    /// 多角形の集まり (create_poly_polygon_rgn) は、一つだけなら create_polygon_rgn と同じ。丸い角の矩形は矩形からはみ出さない
    /// (create_round_rect_rgn)。領域でないハンドルは扱わない。
    #[test]
    fn single_polygons_and_square_corners_agree(area in corner(), mode in 1u32..3) {
        let [l, t, r, b] = area;
        prop_assume!(l != r && t != b);
        let mut kept = Kept::default();
        let points = [l, t, r, t, r, b, l, b];
        prop_assert!(with(&mut kept, &points, |state| create_polygon_rgn(state, (AT, DataLength(4), Number(mode)))).is_ok());
        let mut memory = memory(&points);
        for (at, byte) in (0x3000u32..).zip(4i32.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let shaping = Shaping { regions: &mut kept, guest: Guest::new(&mut memory, process), bits: Bits::Wide };
        prop_assert!(create_poly_polygon_rgn(shaping, (AT, Va::new(0x3000), Number(1), Number(mode))).is_ok());
        prop_assert_eq!(equal_rgn(&mut kept, (Hrgn(1), Hrgn(2))), Ok(Answer::new(1)));
        // 丸い角の矩形は、対角の矩形の外の点を持たない。
        prop_assert!(create_round_rect_rgn(&mut kept, (Coord(l), Coord(t), Coord(r), Coord(b), Extent(4), Extent(4))).is_ok());
        prop_assert!(create_rect_rgn(&mut kept, (Coord(l), Coord(t), Coord(r), Coord(b))).is_ok());
        prop_assert!(combine_rgn(wide(&mut kept), (Hrgn(1), Hrgn(3), Hrgn(4), Number(4))).is_ok());
        prop_assert_eq!(with(&mut kept, &[], |state| get_rgn_box(state, (Hrgn(1), OUT))), Ok(Answer::new(1)));
        prop_assert_eq!(pt_in_region(wide(&mut kept), (Hrgn(9), Coord(0), Coord(0))), Err(Halt::Refused(Gdi32Case::NotRegion.into())));
    }
}
