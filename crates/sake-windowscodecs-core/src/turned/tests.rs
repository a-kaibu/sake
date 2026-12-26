//! 読み方の試験。値は guest/wicguest.golden の源が受けた要求。

use sake_image::{Format, Rect, Size, Turn};

use super::{Piece, Plan, Slab, Space, Way, bounded, holds};
use crate::refusal::Refusal;

/// 13×19 の源。
const UNDER: Size = Size { width: 13, height: 19 };

/// 読みの並び (y、行の数、行の幅、大きさ)。
fn reads(plan: Plan) -> Vec<(u32, u32, u32, u32)> {
    let mut done = 0;
    let mut all = Vec::new();
    while let Ok(Some(piece)) = plan.piece(done) {
        all.push((piece.rect.y, piece.rect.size.height, piece.stride, piece.size));
        done = plan.after(done, piece);
    }
    all
}

#[test]
fn whole_pictures_are_read_in_bands() {
    let plan = Plan::new(Turn::of_options(1), Format::Gray8, [0, 0, 19, 13], UNDER);
    assert_eq!(plan.way, Way::Banded);
    assert_eq!(reads(plan), [(0, 8, 16, 128), (8, 8, 16, 128), (16, 1, 16, 128), (17, 1, 16, 128), (18, 1, 16, 128)]);
    let bits = Plan::new(Turn::of_options(1), Format::BlackWhite, [0, 0, 19, 13], UNDER);
    assert_eq!(bits.way, Way::Single);
    assert_eq!(bits.room(), Ok((4, 4)));
    let part = Plan::new(Turn::of_options(1), Format::Gray8, [0, 0, 18, 13], UNDER);
    assert_eq!(part.way, Way::Whole);
    assert_eq!(reads(part), [(1, 18, 16, 288)]);
}

#[test]
fn rectangles_outside_the_picture_wrap() {
    let plan = Plan::new(Turn::of_options(1), Format::Gray8, [100, 100, 2, 2], UNDER);
    assert_eq!(plan.from, Rect { x: 100, y: 4_294_967_213, size: Size { width: 2, height: 2 } });
    let empty = Plan::new(Turn::of_options(1), Format::Gray8, [0, 0, 2, 0], UNDER);
    assert_eq!(reads(empty), [(17, 2, 0, 0)]);
}

/// 始めの 8 行と、19 行目の 1 行を置く所。
fn landed(option: u32) -> (u32, u32) {
    let plan = Plan::new(Turn::of_options(option), Format::Gray8, [0, 0, 19, 13], UNDER);
    (plan.lands(Slab { done: 0, rows: 8 }), plan.lands(Slab { done: 18, rows: 1 }))
}

#[test]
fn turned_pieces_land_from_the_far_side() {
    // 時計回りと反時計回り。
    assert_eq!((landed(1), landed(3)), ((11, 0), (0, 18)));
}

#[test]
fn a_caller_buffer_is_checked_before_reading() {
    let two = Size { width: 2, height: 3 };
    assert_eq!(holds(Format::Gray8, two, Space { stride: 100, size: 202 }), Ok(()));
    assert_eq!(holds(Format::Gray8, two, Space { stride: 100, size: 201 }), Err(Refusal::InsufficientBuffer));
    assert_eq!(holds(Format::Gray8, two, Space { stride: 0x7FFF_FFFF, size: u32::MAX }), Err(Refusal::ValueOverflow));
    assert_eq!(holds(Format::Gray8, Size { width: 0x7FFF_FFFF, height: 1 }, Space { stride: 100, size: 1024 }), Err(Refusal::ValueOverflow));
}

#[test]
fn a_piece_keeps_the_width_of_the_source_rectangle() {
    let plan = Plan::new(Turn::of_options(2), Format::Gray8, [0, 0, 2, 3], UNDER);
    assert_eq!(plan.piece(0), Ok(Some(Piece { rect: Rect { x: 11, y: 16, size: Size { width: 2, height: 1 } }, stride: 0, size: 0 })));
    assert_eq!(reads(plan).len(), 3);
}

use proptest::prelude::*;

/// 任意の形式 (ビット数の違うもの)。
fn any_format() -> impl Strategy<Value = Format> {
    prop_oneof![Just(Format::BlackWhite), Just(Format::Gray8), Just(Format::Bgr24), Just(Format::Bgra32)]
}

/// 任意の向きの読み方。
fn any_plan() -> impl Strategy<Value = Plan> {
    (0_u32..=27, any_format(), any::<[u8; 4]>(), 0_u32..64, 0_u32..64)
        .prop_map(|(options, format, words, width, height)| Plan::new(Turn::of_options(options), format, words.map(|word| i32::from(word % 70)), Size { width, height }))
}

proptest! {
    /// 受ける大きさは一行のバイト数を返し、ビット数が 32 ビットを超える幅は断る。
    #[test]
    fn a_bounded_size_has_its_row(format in any_format(), width in any::<u32>(), height in 0..4_u32, stride in any::<u32>()) {
        let extent = Size { width, height };
        match bounded(format, extent, stride) {
            Ok(row) => prop_assert_eq!(row, format.row_bytes(width)),
            Err(refusal) => prop_assert_eq!(refusal, Refusal::ValueOverflow),
        }
        if u64::from(width).saturating_mul(u64::from(format.bits())) > u64::from(u32::MAX) {
            prop_assert!(bounded(format, extent, stride).is_err());
        }
    }

    #[test]
    fn reads_cover_the_source_rows_once_from_the_top(plan in any_plan()) {
        let mut done = 0;
        let mut rows = 0_u32;
        while let Some(piece) = plan.piece(done).map_err(|refusal| TestCaseError::fail(format!("{refusal:?}")))? {
            prop_assert_eq!(piece.rect.y, plan.from.y.wrapping_add(rows));
            prop_assert_eq!((piece.rect.x, piece.rect.size.width), (plan.from.x, plan.from.size.width));
            prop_assert_eq!(piece.stride % 4, 0);
            prop_assert!(plan.way == Way::InPlace || piece.size >= piece.stride.saturating_mul(piece.rect.size.height));
            rows = rows.saturating_add(piece.rect.size.height);
            done = plan.after(done, piece);
        }
        prop_assert_eq!(rows, plan.from.size.height);
    }

    #[test]
    fn banded_pieces_land_without_overlap(plan in any_plan()) {
        prop_assume!(plan.way != Way::Whole);
        let mut done = 0;
        let mut taken = vec![false; usize::try_from(plan.from.size.height).map_err(|error| TestCaseError::fail(error.to_string()))?];
        while let Ok(Some(piece)) = plan.piece(done) {
            let rows = piece.rect.size.height;
            let at = plan.lands(Slab { done, rows });
            for row in at..at.saturating_add(rows) {
                let cell = usize::try_from(row).ok().and_then(|row| taken.get_mut(row));
                let cell = cell.ok_or_else(|| TestCaseError::fail("outside"))?;
                prop_assert!(!*cell);
                *cell = true;
            }
            done = plan.after(done, piece);
        }
        prop_assert!(taken.into_iter().all(|hit| hit));
    }

    #[test]
    fn an_accepted_buffer_holds_every_row(format in any_format(), width in any::<u32>(), height in any::<u32>(), stride in any::<u32>(), size in any::<u32>()) {
        if holds(format, Size { width, height }, Space { stride, size }).is_ok() && height > 0 {
            let row = format.row_bytes(width);
            prop_assert!(u64::from(stride).saturating_mul(u64::from(height).saturating_sub(1)).saturating_add(row) <= u64::from(size));
        }
    }
}
