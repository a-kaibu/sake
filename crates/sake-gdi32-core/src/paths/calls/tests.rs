//! パスの記録の順と、読み出した点が記録した線のとおりか。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::gdi::figure::{Figure, Segment};
use sake_raster::gdi::map::{Bits, Mapping};
use sake_winapi::guest::Guest;

use super::*;
use crate::dc::{Attributes, Dcs, Hgdi};
use crate::placement::Placement;

/// 一つだけの DC。
struct One {
    path: Bracket,
    attributes: Attributes,
    place: Placement,
}

impl One {
    fn new() -> Self {
        Self { path: Bracket::None, attributes: Attributes::new(Hgdi(1)), place: Placement::INITIAL }
    }
}

const DC: Hdc = Hdc(1);
const POINTS: Va = Va::new(0x1000);
const TYPES: Va = Va::new(0x2000);

impl Dcs for One {
    fn attributes(&self, dc: Hdc) -> Option<&Attributes> {
        (dc == DC).then_some(&self.attributes)
    }

    fn attributes_mut(&mut self, dc: Hdc) -> Option<&mut Attributes> {
        (dc == DC).then_some(&mut self.attributes)
    }

    fn placement(&self, dc: Hdc) -> Option<&Placement> {
        (dc == DC).then_some(&self.place)
    }

    fn put_mapping(&mut self, _: Hdc, _: Mapping) -> Option<()> {
        None
    }
}

impl Paths for One {
    fn path(&self, dc: Hdc) -> Option<&Bracket> {
        (dc == DC).then_some(&self.path)
    }

    fn path_mut(&mut self, dc: Hdc) -> Option<&mut Bracket> {
        (dc == DC).then_some(&mut self.path)
    }
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

/// 点と型の書き先と、限りの書き先のあるメモリ。
fn memory() -> BTreeMap<u32, u8> {
    (POINTS.get()..POINTS.get().wrapping_add(64)).chain(TYPES.get()..TYPES.get().wrapping_add(8)).map(|at| (at, 0)).collect()
}

fn narrow(one: &mut One) -> Altering<'_> {
    Altering { dcs: one, bits: Bits::Narrow }
}

/// 記録の途中のパスへ、`from` から `to` への線を足す。
fn line(one: &mut One, from: (i32, i32), to: (i32, i32)) {
    let at = |(x, y): (i32, i32)| (i64::from(x).saturating_mul(16), i64::from(y).saturating_mul(16));
    let figure = Figure { start: at(from), segments: vec![Segment::Line(at(to))], closed: false };
    one.path.recording().expect("記録の途中").add(Some(figure));
}

/// `GetPath` を大きさ `count` で呼ぶ。
fn got(one: &mut One, memory: &mut BTreeMap<u32, u8>, count: u32) -> Result<Answer, Halt> {
    get_path(Reading { bits: Bits::Narrow, dcs: one, guest: Guest::new(memory, process()) }, (DC, POINTS, TYPES, DataLength(count)))
}

proptest! {
    /// begin_path・線・close_figure・end_path の後の get_path は、記録した点を書く。flatten_path は線だけのパスを変えず、
    /// abort_path の後は無い。
    #[test]
    fn recorded_points_come_back(a in (-500i32..500, -500i32..500), b in (-500i32..500, -500i32..500)) {
        prop_assume!(a != b);
        let mut one = One::new();
        let mut memory = memory();
        prop_assert_eq!(end_path(narrow(&mut one), (DC,)), Ok(Answer::new(FALSE)));
        prop_assert_eq!(close_figure(narrow(&mut one), (DC,)), Ok(Answer::new(FALSE)));
        prop_assert_eq!(begin_path(narrow(&mut one), (DC,)), Ok(Answer::new(TRUE)));
        line(&mut one, a, b);
        prop_assert_eq!(close_figure(narrow(&mut one), (DC,)), Ok(Answer::new(TRUE)));
        prop_assert_eq!(end_path(narrow(&mut one), (DC,)), Ok(Answer::new(TRUE)));
        prop_assert_eq!(flatten_path(narrow(&mut one), (DC,)), Ok(Answer::new(TRUE)));
        prop_assert_eq!(got(&mut one, &mut memory, 0), Ok(Answer::new(2)));
        prop_assert_eq!(got(&mut one, &mut memory, 1), Ok(Answer::new(NO_PATH)));
        prop_assert_eq!(got(&mut one, &mut memory, 8), Ok(Answer::new(2)));
        let read = Guest::new(&mut memory, process()).read::<16>(POINTS).expect("点");
        let expected: Vec<u8> = [a.0, a.1, b.0, b.1].into_iter().flat_map(i32::to_le_bytes).collect();
        prop_assert_eq!(read.as_slice(), expected.as_slice());
        prop_assert_eq!(abort_path(narrow(&mut one), (DC,)), Ok(Answer::new(TRUE)));
        prop_assert_eq!(got(&mut one, &mut memory, 8), Ok(Answer::new(NO_PATH)));
    }

    /// set_miter_limit は 1 以上の限りだけを覚え、get_miter_limit で読み返せる。NULL の DC は ERROR_INVALID_HANDLE、DC でない
    /// ハンドルは扱わない。
    #[test]
    fn the_miter_limit_is_kept(limit in 0.0f32..50.0) {
        let mut one = One::new();
        let mut memory = memory();
        let set = set_miter_limit(Reading { bits: Bits::Narrow, dcs: &mut one, guest: Guest::new(&mut memory, process()) }, (DC, Number(limit.to_bits()), POINTS));
        prop_assert_eq!(set, Ok(Answer::new(u32::from(limit >= 1.0))));
        let unwritable = get_miter_limit(Reading { bits: Bits::Narrow, dcs: &mut one, guest: Guest::new(&mut memory, process()) }, (DC, Va::new(0x9000)));
        prop_assert_eq!(unwritable, Ok(Answer::new(FALSE)));
        let read = get_miter_limit(Reading { bits: Bits::Narrow, dcs: &mut one, guest: Guest::new(&mut memory, process()) }, (DC, POINTS));
        prop_assert_eq!(read, Ok(Answer::new(TRUE)));
        let kept = Guest::new(&mut memory, process()).read::<4>(POINTS).expect("限り");
        let expected = if limit >= 1.0 { limit } else { 10.0 };
        prop_assert_eq!(f32::from_le_bytes(kept).to_bits(), expected.to_bits());
        prop_assert_eq!(begin_path(narrow(&mut one), (Hdc(0),)), Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
        prop_assert_eq!(begin_path(narrow(&mut one), (Hdc(9),)), Err(Halt::Refused(Gdi32Case::NotDc.into())));
        let wide = end_path(Altering { dcs: &mut one, bits: Bits::Wide }, (DC,));
        prop_assert_eq!(wide, Ok(Answer::fail(WinError::CAN_NOT_COMPLETE, FALSE)));
    }
}
