//! 読み方の試験。値は guest/wicguest.golden の源が受けた要求。

use sake_image::{Format, Rect, Size, Turn};

use super::{Piece, Plan, Way, holds};
use sake_windowscodecs_core::refusal::Refusal;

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

#[test]
fn turned_pieces_land_from_the_far_side() {
    let clockwise = Plan::new(Turn::of_options(1), Format::Gray8, [0, 0, 19, 13], UNDER);
    assert_eq!((clockwise.lands(0, 8), clockwise.lands(18, 1)), (11, 0));
    let counter = Plan::new(Turn::of_options(3), Format::Gray8, [0, 0, 19, 13], UNDER);
    assert_eq!((counter.lands(0, 8), counter.lands(18, 1)), (0, 18));
}

#[test]
fn a_caller_buffer_is_checked_before_reading() {
    let two = Size { width: 2, height: 3 };
    assert_eq!(holds(Format::Gray8, two, 100, 202), Ok(()));
    assert_eq!(holds(Format::Gray8, two, 100, 201), Err(Refusal::InsufficientBuffer));
    assert_eq!(holds(Format::Gray8, two, 0x7FFF_FFFF, u32::MAX), Err(Refusal::ValueOverflow));
    assert_eq!(holds(Format::Gray8, Size { width: 0x7FFF_FFFF, height: 1 }, 100, 1024), Err(Refusal::ValueOverflow));
}

#[test]
fn a_piece_keeps_the_width_of_the_source_rectangle() {
    let plan = Plan::new(Turn::of_options(2), Format::Gray8, [0, 0, 2, 3], UNDER);
    assert_eq!(plan.piece(0), Ok(Some(Piece { rect: Rect { x: 11, y: 16, size: Size { width: 2, height: 1 } }, stride: 0, size: 0 })));
    assert_eq!(reads(plan).len(), 3);
}
