//! 線と図形の関数の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::gdi::map::Bits;
use sake_winapi::args::{Coord, DataLength, Extent, Hdc, Number, RecordableDc, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::arcs::{angle_arc, arc, arc_to, chord, pie};
use super::boxes::{ellipse, rectangle, round_rect};
use super::draw::poly_draw;
use super::lines::{Recorder, Recording, line_to, point_counts, poly_polyline, polyline, polyline_to};
use super::polys::{poly_bezier, poly_bezier_to, poly_polygon, polygon};
use super::{FALSE, TRUE};
use crate::canvas::fake::Fake;
use crate::clipping::Table;
use crate::colorref::ColorRef;
use crate::dc::Hgdi;
use crate::drawing::Drawing;
use crate::placement::Start;
use crate::drawing::testing::{Counted, DC, canvas};
use crate::tools::Pen;

const POINTS: u32 = 0x1000;
const COUNTS: u32 = 0x2000;

impl Recorder for Fake {
    fn record_line_to(&mut self, _: Hgdi, _: sake_raster::geom::Point<i32>) -> bool {
        false
    }
}

/// 黒いペンを持つ DC。
fn table(recording: bool) -> Fake {
    let mut table = canvas();
    if let Some(pen) = Pen::made(0, 1, ColorRef::new(0x00FF_FFFF)) {
        table.put_pen(pen);
    }
    if recording && let Some(held) = table.dc_mut(Hgdi(DC)) {
        held.path.begin();
    }
    table
}

/// 点の列と、折れ線ごとの数 `counts`。
fn memory(points: &[(i32, i32)], counts: &[u32]) -> Counted {
    let points = points.iter().flat_map(|&(x, y)| [x.to_le_bytes(), y.to_le_bytes()]).flatten();
    let counts = counts.iter().flat_map(|count| count.to_le_bytes());
    Counted::new((POINTS..).zip(points).chain((COUNTS..).zip(counts)).collect::<BTreeMap<_, _>>())
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn lent<'a>(table: &'a mut Fake, memory: &'a mut Counted) -> Drawing<'a> {
    Drawing { table, guest: Guest::new(memory, process()), bits: Bits::Narrow }
}

fn triangle() -> impl Strategy<Value = Vec<(i32, i32)>> {
    prop::collection::vec((0..8_i32, 0..8_i32), 4)
}

fn value(answer: Result<Answer, Halt>) -> Result<u32, Halt> {
    answer.map(|answer| answer.value)
}

fn box_args() -> impl Strategy<Value = (i32, i32, i32, i32)> {
    (0..4_i32, 0..4_i32, 5..8_i32, 5..8_i32)
}

proptest! {
    #[test]
    fn line_to_moves_the_position(x in 0..8_i32, y in 0..8_i32, recording in any::<bool>()) {
        let mut table = table(recording);
        let mut memory = memory(&[], &[]);
        let made = Recording { table: &mut table, guest: Guest::new(&mut memory, process()), bits: Bits::Narrow };
        prop_assert_eq!(value(line_to(made, (RecordableDc(DC), Coord(x), Coord(y)))), Ok(TRUE));
        let at = table.dc_mut(Hgdi(DC)).map(|held| held.place().start());
        prop_assert_eq!(at, Some(Start::Logical([x, y])));
    }

    #[test]
    fn point_lists_are_drawn(points in triangle(), recording in any::<bool>()) {
        let mut table = table(recording);
        let mut memory = memory(&points, &[2, 2]);
        let at = (Hdc(DC), Va::new(POINTS), DataLength(4));
        prop_assert_eq!(value(polygon(lent(&mut table, &mut memory), at)), Ok(TRUE));
        prop_assert_eq!(value(polyline(lent(&mut table, &mut memory), at)), Ok(TRUE));
        prop_assert_eq!(value(polyline_to(lent(&mut table, &mut memory), at)), Ok(TRUE));
        prop_assert_eq!(value(poly_bezier(lent(&mut table, &mut memory), at)), Ok(TRUE));
        let three = (Hdc(DC), Va::new(POINTS), DataLength(3));
        prop_assert_eq!(value(poly_bezier_to(lent(&mut table, &mut memory), three)), Ok(TRUE));
        let many = (Hdc(DC), Va::new(POINTS), Va::new(COUNTS), Number(2));
        prop_assert_eq!(value(poly_polygon(lent(&mut table, &mut memory), many)), Ok(TRUE));
        prop_assert_eq!(value(poly_polyline(lent(&mut table, &mut memory), many)), Ok(TRUE));
    }

    #[test]
    fn poly_draw_ends_at_the_last_point(points in triangle(), moves in prop::array::uniform4(any::<bool>()), recording in any::<bool>()) {
        let mut table = table(recording);
        // PT_MOVETO は 6、PT_LINETO は 2。
        let kinds = u32::from_le_bytes(moves.map(|moved| if moved { 6 } else { 2 }));
        let mut memory = memory(&points, &[kinds]);
        let args = (Hdc(DC), Va::new(POINTS), Va::new(COUNTS), DataLength(4));
        prop_assert_eq!(value(poly_draw(lent(&mut table, &mut memory), args)), Ok(TRUE));
        let at = table.dc_mut(Hgdi(DC)).map(|held| held.place().start());
        prop_assert_eq!(at, points.last().map(|&(x, y)| Start::Logical([x, y])));
    }

    #[test]
    fn too_few_points_draw_nothing(count in 0..2_u32) {
        let mut table = table(false);
        let mut memory = memory(&[(0, 0)], &[]);
        prop_assert_eq!(value(polygon(lent(&mut table, &mut memory), (Hdc(DC), Va::new(POINTS), DataLength(count)))), Ok(FALSE));
        prop_assert_eq!(memory.drawn, 0);
    }

    #[test]
    fn a_short_polyline_is_refused_by_the_counts(counts in prop::collection::vec(0..5_u32, 1..4)) {
        let words: Vec<[u8; 4]> = counts.iter().map(|count| count.to_le_bytes()).collect();
        prop_assert_eq!(point_counts(&words).is_some(), counts.iter().all(|&count| count >= 2));
    }

    #[test]
    fn shapes_are_drawn((left, top, right, bottom) in box_args(), recording in any::<bool>()) {
        let mut table = table(recording);
        let mut memory = memory(&[], &[]);
        let sides = (Hdc(DC), Coord(left), Coord(top), Coord(right), Coord(bottom));
        prop_assert_eq!(value(rectangle(lent(&mut table, &mut memory), sides)), Ok(TRUE));
        prop_assert_eq!(value(ellipse(lent(&mut table, &mut memory), sides)), Ok(TRUE));
        let round = (Hdc(DC), Coord(left), Coord(top), Coord(right), Coord(bottom), Extent(2), Extent(2));
        prop_assert_eq!(value(round_rect(lent(&mut table, &mut memory), round)), Ok(TRUE));
    }

    #[test]
    fn arcs_are_drawn((left, top, right, bottom) in box_args(), recording in any::<bool>()) {
        let mut table = table(recording);
        let mut memory = memory(&[], &[]);
        let args = (Hdc(DC), Coord(left), Coord(top), Coord(right), Coord(bottom), Coord(left), Coord(top), Coord(right), Coord(bottom));
        for draw in [arc, chord, pie, arc_to] {
            prop_assert_eq!(value(draw(lent(&mut table, &mut memory), args)), Ok(TRUE));
        }
        let sweep = (Hdc(DC), Coord(4), Coord(4), Number(3), SingleBits(0.0_f32.to_bits()), SingleBits(90.0_f32.to_bits()));
        prop_assert_eq!(value(angle_arc(lent(&mut table, &mut memory), sweep)), Ok(TRUE));
    }
}
