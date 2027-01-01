//! 呼び出しの列を、属性を語で持つ小さなモデルに同じ順に当てて比べる。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Color, Coord, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use sake_raster::gdi::map::Mapping;

use super::super::{Attributes, Dcs, Hgdi, Value};
use crate::placement::Placement;
use super::*;

/// DC 1 だけがある表。
pub(crate) struct One(pub(crate) Attributes);

impl Dcs for One {
    fn attributes(&self, dc: Hdc) -> Option<&Attributes> {
        (dc.0 == 1).then_some(&self.0)
    }

    fn attributes_mut(&mut self, dc: Hdc) -> Option<&mut Attributes> {
        (dc.0 == 1).then_some(&mut self.0)
    }

    fn placement(&self, _: Hdc) -> Option<&Placement> {
        None
    }

    fn put_mapping(&mut self, _: Hdc, _: Mapping) -> Option<()> {
        None
    }
}

type Setter = fn(&mut dyn Dcs, Hdc, u32) -> Result<Answer, Halt>;
type Getter = fn(&mut dyn Dcs, Hdc) -> Result<Answer, Halt>;

/// 置く関数、読む関数、作ったときの値。
const PAIRS: [(Setter, Getter, u32); 12] = [
    (|d, h, v| set_bk_color(d, (h, Color(v))), |d, h| get_bk_color(d, (h,)), 0x00FF_FFFF),
    (|d, h, v| set_bk_mode(d, (h, Number(v))), |d, h| get_bk_mode(d, (h,)), 2),
    (|d, h, v| set_stretch_blt_mode(d, (h, Number(v))), |d, h| get_stretch_blt_mode(d, (h,)), 1),
    (|d, h, v| set_poly_fill_mode(d, (h, Number(v))), |d, h| get_poly_fill_mode(d, (h,)), 1),
    (|d, h, v| set_rop2(d, (h, Number(v))), |d, h| get_rop2(d, (h,)), 13),
    (|d, h, v| set_text_color(d, (h, Color(v))), |d, h| get_text_color(d, (h,)), 0),
    (|d, h, v| set_text_align(d, (h, Number(v))), |d, h| get_text_align(d, (h,)), 0),
    (|d, h, v| set_text_character_extra(d, (h, Number(v))), |d, h| get_text_character_extra(d, (h,)), 0),
    (|d, h, v| set_dc_brush_color(d, (h, Color(v))), |d, h| get_dc_brush_color(d, (h,)), 0x00FF_FFFF),
    (|d, h, v| set_dc_pen_color(d, (h, Color(v))), |d, h| get_dc_pen_color(d, (h,)), 0),
    (|d, h, v| set_layout(d, (h, Number(v))), |d, h| get_layout(d, (h,)), 0),
    (|d, h, v| set_arc_direction(Arcs { dcs: d, width: Word::Narrow }, (h, Number(v))), |d, h| get_arc_direction(d, (h,)), 1),
];

proptest! {
    /// 置く関数は前の値を返し、読む関数は最後に置いた値を返し、他の属性は変わらない。円弧の向きだけは 1 か 2 を覚える。
    #[test]
    fn attributes_follow_the_model(calls in prop::collection::vec((0..PAIRS.len(), any::<bool>(), prop_oneof![0_u32..4, any::<u32>()]), 0..40)) {
        let mut table = One(Attributes::new(Hgdi(7)));
        let mut model = PAIRS.map(|(_, _, initial)| initial);
        for (which, puts, value) in calls {
            let (set, get, _) = PAIRS[which];
            if puts {
                let kept = which != 11 || value == 1 || value == 2;
                let answer = set(&mut table, Hdc(1), value).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
                prop_assert_eq!(answer, Answer::new(if kept { model[which] } else { 0 }));
                if kept {
                    model[which] = value;
                }
            }
            for ((_, read, _), expected) in PAIRS.iter().zip(model) {
                prop_assert_eq!(read(&mut table, Hdc(1)), Ok(Answer::new(expected)));
            }
            prop_assert_eq!(get(&mut table, Hdc(1)), Ok(Answer::new(model[which])));
        }
    }

    /// NULL の DC はどの関数も DC に何もせず、最後のエラーは測った通り: 読む関数は変えず、置く関数は関数ごとのエラー。
    #[test]
    fn null_dc_changes_nothing(which in 0..PAIRS.len(), value in any::<u32>()) {
        let mut table = One(Attributes::new(Hgdi(7)));
        let (set, get, _) = PAIRS[which];
        // 色と向き (8 から 10) は読むときも ERROR_INVALID_PARAMETER。
        let read = (8..11).contains(&which).then_some(WinError::INVALID_PARAMETER);
        let put = match which {
            7..=9 => Some(WinError::INVALID_PARAMETER),
            11 => None,
            _ => Some(WinError::INVALID_HANDLE),
        };
        prop_assert_eq!(set(&mut table, Hdc(0), value).map(|answer| answer.error), Ok(put));
        prop_assert_eq!(get(&mut table, Hdc(0)).map(|answer| answer.error), Ok(read));
        prop_assert_eq!(table.0, Attributes::new(Hgdi(7)));
    }

    /// ブラシの原点: 置くと前の答えを書き、次に読むと置いた点。
    #[test]
    fn brush_origin_round_trips(first in any::<(i32, i32)>(), second in any::<(i32, i32)>()) {
        let mut table = One(Attributes::new(Hgdi(7)));
        let mut memory: BTreeMap<u32, u8> = (0x100..0x108).map(|at| (at, 0)).collect();
        for (point, before) in [(first, (0, 0)), (second, first)] {
            let state = Origin { dcs: &mut table, guest: Guest::sole(&mut memory) };
            prop_assert_eq!(set_brush_org_ex(state, (Hdc(1), Coord(point.0), Coord(point.1), Va::new(0x100))), Ok(Answer::new(1)));
            let written: Vec<u8> = memory.values().copied().collect();
            prop_assert_eq!(written, point_bytes(Point { x: before.0, y: before.1 }).to_vec());
            let state = Origin { dcs: &mut table, guest: Guest::sole(&mut memory) };
            prop_assert_eq!(get_brush_org_ex(state, (Hdc(1), Va::new(0x100))), Ok(Answer::new(1)));
            let written: Vec<u8> = memory.values().copied().collect();
            prop_assert_eq!(written, point_bytes(Point { x: point.0, y: point.1 }).to_vec());
        }
    }

    /// 円弧の向きは 1 と 2 だけを覚え、他の値は 0 を返して変えない。最後のエラーを置くのは x64 だけ。
    #[test]
    fn arc_direction_keeps_only_turns(direction in 0_u32..5, wide in any::<bool>()) {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let mut table = One(Attributes::new(Hgdi(7)));
        let turns = direction == 1 || direction == 2;
        let told = match (turns, wide) {
            (true, _) => Answer::new(1),
            (false, false) => Answer::new(0),
            (false, true) => Answer::fail(WinError::INVALID_PARAMETER, 0),
        };
        prop_assert_eq!(set_arc_direction(Arcs { dcs: &mut table, width }, (Hdc(1), Number(direction))), Ok(told));
        let now = if turns { direction } else { 1 };
        prop_assert_eq!(get_arc_direction(&mut table, (Hdc(1),)), Ok(Answer::new(now)));
        prop_assert_eq!(table.0.set_arc_direction(direction), turns.then_some(now));
    }

    /// 文字の間隔は負も覚え、向きと同じく置いた語がそのまま読める。
    #[test]
    fn extra_and_layout_keep_any_word(extra in any::<u32>(), layout in any::<u32>()) {
        let mut table = One(Attributes::new(Hgdi(7)));
        prop_assert_eq!(set_text_character_extra(&mut table, (Hdc(1), Number(extra))), Ok(Answer::new(0)));
        prop_assert_eq!(get_text_character_extra(&mut table, (Hdc(1),)), Ok(Answer::new(extra)));
        prop_assert_eq!(set_layout(&mut table, (Hdc(1), Number(layout))), Ok(Answer::new(0)));
        prop_assert_eq!(table.0.replace(Value::Layout, 0), layout);
        prop_assert_eq!(get_layout(&mut table, (Hdc(1),)), Ok(Answer::new(0)));
    }
}

/// `dcs` と `memory` を借りた状態。
pub(crate) fn lent<'a>(dcs: &'a mut One, memory: &'a mut BTreeMap<u32, u8>) -> Origin<'a> {
    Origin { dcs, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
}
