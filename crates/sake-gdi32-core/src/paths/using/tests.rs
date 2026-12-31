//! できたパスを使う関数の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::gdi::map::Bits;
use sake_winapi::guest::Guest;
use sake_raster::gdi::figure::Figure;

use super::super::drawing::{fill_path, stroke_and_fill_path, stroke_path};
use super::*;
use crate::canvas::fake::Fake;
use crate::colorref::ColorRef;
use crate::drawing::Drawing;
use crate::drawing::testing::Counted;
use crate::tools::{Brush, Pen};

const DC: u32 = 5;
const BITMAP: Hgdi = Hgdi(7);
/// `CombineRgn` の `RGN_COPY`。
const COPY: u32 = 5;

/// 矩形のできたパスを持つ DC。
fn recorded((left, top, right, bottom): (i64, i64, i64, i64)) -> Fake {
    let mut table = Fake::default();
    table.memory_dc((Hgdi(DC), BITMAP), 32);
    let corners = [(left, top), (right, top), (right, bottom), (left, bottom)].map(|(x, y)| (x.saturating_mul(16), y.saturating_mul(16)));
    if let Some(held) = table.dc_mut(Hgdi(DC)) {
        held.path.begin();
        if let Some(recording) = held.path.recording() {
            recording.add(Figure::polyline(&corners, true));
        }
        held.path.end();
    }
    table
}

fn rect() -> impl Strategy<Value = (i64, i64, i64, i64)> {
    (0..10_i64, 0..10_i64, 1..10_i64, 1..10_i64).prop_map(|(left, top, width, height)| (left, top, left.saturating_add(width), top.saturating_add(height)))
}

fn has_path(table: &Fake) -> bool {
    table.dc(Hgdi(DC)).is_some_and(|held| held.path.finished().is_some())
}

proptest! {
    #[test]
    fn a_path_becomes_a_region_only_once(sides in rect()) {
        let mut table = recorded(sides);
        prop_assert!(path_to_region(&mut table, (Hdc(DC),)).is_ok_and(|answer| answer.value != 0));
        prop_assert!(!has_path(&table));
        prop_assert_eq!(path_to_region(&mut table, (Hdc(DC),)).map(|answer| answer.value), Ok(FALSE));
    }

    #[test]
    fn selecting_the_path_sets_the_clip(sides in rect()) {
        let mut table = recorded(sides);
        prop_assert_eq!(select_clip_path(&mut table, (Hdc(DC), Number(COPY))).map(|answer| answer.value), Ok(TRUE));
        prop_assert!(!has_path(&table));
        prop_assert!(table.dc(Hgdi(DC)).is_some_and(|held| held.clip.is_some()));
    }

    #[test]
    fn an_unknown_mode_keeps_the_path(sides in rect(), mode in 6..100_u32) {
        let mut table = recorded(sides);
        prop_assert_eq!(select_clip_path(&mut table, (Hdc(DC), Number(mode))).map(|answer| answer.value), Ok(FALSE));
        prop_assert!(has_path(&table));
    }

    #[test]
    fn a_path_widened_by_the_default_nib_stays_a_path(sides in rect()) {
        let mut table = recorded(sides);
        prop_assert_eq!(widen_path(&mut table, (Hdc(DC),)).map(|answer| answer.value), Ok(TRUE));
        prop_assert!(has_path(&table));
    }

    #[test]
    fn taking_removes_the_path(sides in rect()) {
        let mut table = recorded(sides);
        prop_assert!(taken(&mut table, Hdc(DC)).is_ok_and(|path| path.is_ok()));
        prop_assert!(!has_path(&table));
    }

    #[test]
    fn a_null_dc_fails_with_invalid_handle(mode in 0..10_u32) {
        let mut table = recorded((0, 0, 1, 1));
        let failed = Answer::fail(WinError::INVALID_HANDLE, FALSE);
        prop_assert_eq!(path_to_region(&mut table, (Hdc(0),)), Ok(failed));
        prop_assert_eq!(select_clip_path(&mut table, (Hdc(0), Number(mode))), Ok(failed));
        prop_assert_eq!(widen_path(&mut table, (Hdc(0),)), Ok(failed));
    }

    #[test]
    fn drawing_a_path_takes_it(sides in rect(), which in 0..3_usize) {
        let mut table = recorded(sides);
        table.put_brush(Brush::Solid(ColorRef::new(0x0000_00FF)));
        if let Some(pen) = Pen::made(0, 1, ColorRef::new(0x00FF_0000)) {
            table.put_pen(pen);
        }
        let mut memory = Counted::new(BTreeMap::new());
        let draw = [stroke_path, fill_path, stroke_and_fill_path][which];
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let lent = Drawing { table: &mut table, guest: Guest::new(&mut memory, process), bits: Bits::Narrow };
        prop_assert_eq!(draw(lent, (Hdc(DC),)).map(|answer| answer.value), Ok(TRUE));
        prop_assert!(!has_path(&table));
    }

    #[test]
    fn drawing_without_a_path_is_false(which in 0..3_usize) {
        let mut table = Fake::default();
        table.memory_dc((Hgdi(DC), BITMAP), 32);
        let mut memory = Counted::new(BTreeMap::new());
        let draw = [stroke_path, fill_path, stroke_and_fill_path][which];
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let lent = Drawing { table: &mut table, guest: Guest::new(&mut memory, process), bits: Bits::Narrow };
        prop_assert_eq!(draw(lent, (Hdc(DC),)).map(|answer| answer.value), Ok(FALSE));
    }
}
