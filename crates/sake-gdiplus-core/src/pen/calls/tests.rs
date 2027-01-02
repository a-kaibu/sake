//! ペンを作る・消す性質。単位の受け付けは `sake-gdiplus-rules` が確かめる。

use sake_winapi::portable::HandleOut;
use proptest::prelude::*;

use super::compound::*;
use super::custom::*;
use sake_gdiplus_rules::cap::Cap;
use sake_winapi::args::GpCap;
use super::dash::*;
use super::ends::*;
use super::*;
use sake_winapi::args::GpBrush;
use sake_gdiplus_rules::brush::Brush;
use crate::cases::GdiplusCase;
use crate::testing::{BASE, Mapped, PLACES, fault};

struct World {
    made: u32,
    pens: BTreeMap<u32, Pen>,
    brushes: BTreeMap<u32, Brush>,
    caps: BTreeMap<u32, Cap>,
    memory: Mapped,
}

impl World {
    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, pens: &mut self.pens, brushes: &self.brushes, caps: &mut self.caps, guest: self.memory.guest() }
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_pen_of_a_solid_brush_is_a_pen_of_its_color(color: u32, width: u32, unit in 0_u32..8) {
        let width = Real::from_bits(width);
        let mut world = World { made: 0, pens: BTreeMap::new(), brushes: BTreeMap::from([(9, Brush::Solid { color })]), caps: BTreeMap::new(), memory: Mapped::new(&[7; PLACES]) };
        let made = create_pen_from_brush(world.state(true), (GpBrush(9), width, EnumNumber(unit), HandleOut::narrow(Va::new(BASE))));
        let expected = Pen::of(Spec { color, width, unit });
        prop_assert_eq!(made, Ok(status(if expected.is_some() { Status::Ok } else { Status::InvalidParameter })));
        prop_assert_eq!(world.pens.values().next().map(|pen| (pen.color(), pen.unit())), expected.map(|pen| (pen.color(), pen.unit())));
        prop_assert_eq!(create_pen_from_brush(world.state(true), (GpBrush(0), width, EnumNumber(unit), HandleOut::narrow(Va::new(BASE)))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn the_ends_are_read_and_changed(start: u32, finish: u32, dash in 0_u32..6, join: u32, miter: u32) {
        let mut world = World { made: 0, pens: BTreeMap::new(), brushes: BTreeMap::new(), caps: BTreeMap::new(), memory: Mapped::new(&[0; PLACES]) };
        let Some(pen) = Pen::of(Spec { color: 1, width: Real::ONE, unit: 2 }) else { return Ok(()) };
        world.pens.insert(1, pen);
        let (pen, limit) = (GpPen(1), Real::from_bits(miter));
        let ok = || Ok(status(Status::Ok));
        prop_assert_eq!(set_pen_line_cap(world.state(true), (pen, EnumNumber(start), EnumNumber(finish), EnumNumber(dash))), ok());
        prop_assert_eq!(set_pen_start_cap(world.state(true), (pen, EnumNumber(start))), ok());
        prop_assert_eq!(set_pen_end_cap(world.state(true), (pen, EnumNumber(finish))), ok());
        prop_assert_eq!(set_pen_dash_cap(world.state(true), (pen, EnumNumber(dash))), ok());
        prop_assert_eq!(set_pen_line_join(world.state(true), (pen, EnumNumber(join))), ok());
        prop_assert_eq!(set_pen_miter_limit(world.state(true), (pen, limit)), ok());
        prop_assert_eq!(set_pen_mode(world.state(true), (pen, EnumNumber(join))), ok());
        let mut ends = sake_gdiplus_rules::pen::ends::Ends::default();
        (ends.start, ends.finish, ends.join) = (start, finish, join);
        ends.set_dash(dash);
        ends.set_miter(limit);
        ends.mode = join;
        prop_assert_eq!(world.pens.get(&1).map(|found| found.ends), Some(ends));
        for get in [get_pen_start_cap, get_pen_end_cap, get_pen_dash_cap, get_pen_line_join, get_pen_miter_limit, get_pen_mode] {
            prop_assert_eq!(get(world.state(true), (pen, Va::new(BASE))), ok());
            prop_assert_eq!(get(world.state(true), (pen, Va::new(0))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(get(world.state(true), (GpPen(0), Va::new(BASE))), Ok(status(Status::InvalidParameter)));
        }
    }

    #[test]
    fn the_custom_caps_are_copied(side in 0_u32..2, set in any::<bool>()) {
        let mut world = World { made: 5, pens: BTreeMap::new(), brushes: BTreeMap::new(), caps: BTreeMap::new(), memory: Mapped::new(&[7; PLACES]) };
        let Some(pen) = Pen::of(Spec { color: 1, width: Real::ONE, unit: 2 }) else { return Ok(()) };
        world.pens.insert(1, pen);
        world.caps.insert(2, Cap::plain(0, Real::ZERO));
        let (pen, out) = (GpPen(1), HandleOut::narrow(Va::new(BASE)));
        let ok = || Ok(status(Status::Ok));
        if set {
            let result = if side == 0 { set_custom_start_cap(world.state(true), (pen, GpCap(2))) } else { set_custom_end_cap(world.state(true), (pen, GpCap(2))) };
            prop_assert_eq!(result, ok());
        }
        let result = if side == 0 { get_custom_start_cap(world.state(true), (pen, out)) } else { get_custom_end_cap(world.state(true), (pen, out)) };
        prop_assert_eq!(result, ok());
        prop_assert_eq!(world.caps.len(), if set { 2 } else { 1 });
    }

    #[test]
    fn the_compound_is_read_and_changed(count in 0_u32..5, wanted in 0_u32..5) {
        let marks: Vec<u8> = [0.0_f32, 0.25, 0.5, 0.75, 1.0].into_iter().zip(0..count).flat_map(|(mark, _)| mark.to_le_bytes()).collect();
        let mut bytes = marks.clone();
        bytes.resize(PLACES, 0);
        let mut world = World { made: 0, pens: BTreeMap::new(), brushes: BTreeMap::new(), caps: BTreeMap::new(), memory: Mapped::new(&bytes) };
        let Some(pen) = Pen::of(Spec { color: 1, width: Real::ONE, unit: 2 }) else { return Ok(()) };
        world.pens.insert(1, pen);
        let (pen, out) = (GpPen(1), Va::new(BASE));
        let accepted = count >= 2 && count.is_multiple_of(2);
        let expected = if accepted { Status::Ok } else { Status::InvalidParameter };
        prop_assert_eq!(set_compound_array(world.state(true), (pen, out, EnumNumber(count))), Ok(status(expected)));
        let stored = if accepted { count } else { 0 };
        let expected = if wanted <= stored { Status::Ok } else { Status::InvalidParameter };
        prop_assert_eq!(get_compound_array(world.state(true), (pen, out, EnumNumber(wanted))), Ok(status(expected)));
        prop_assert_eq!(get_compound_count(world.state(true), (pen, out)), Ok(status(Status::Ok)));
    }

    #[test]
    fn the_dashes_are_read_and_changed(style in 0_u32..8, lengths in proptest::collection::vec(0.5_f32..4.0, 1..5), offset: u32, wanted in 0_u32..6) {
        let mut world = World { made: 0, pens: BTreeMap::new(), brushes: BTreeMap::new(), caps: BTreeMap::new(), memory: Mapped::new(&[0; PLACES]) };
        let Some(pen) = Pen::of(Spec { color: 1, width: Real::ONE, unit: 2 }) else { return Ok(()) };
        world.pens.insert(1, pen);
        let (pen, out) = (GpPen(1), Va::new(BASE));
        let ok = || Ok(status(Status::Ok));
        prop_assert_eq!(set_dash_style(world.state(true), (pen, EnumNumber(style))), ok());
        prop_assert_eq!(set_dash_offset(world.state(true), (pen, Real::from_bits(offset))), ok());
        let mut dash = sake_gdiplus_rules::pen::dash::Dash::SOLID;
        dash.set_style(style);
        dash.set_offset(Real::from_bits(offset));
        prop_assert_eq!(world.pens.get(&1).map(|found| found.dash.clone()), Some(dash));
        for (index, length) in lengths.iter().enumerate() {
            let at = u32::try_from(index).map_or(0, |index| BASE.saturating_add(index.saturating_mul(4)));
            prop_assert!(world.memory.put_words(at, &[length.to_bits()]).is_some());
        }
        let count: u32 = sake_num::Clamped::clamped(lengths.len());
        prop_assert_eq!(set_dash_array(world.state(true), (pen, out, EnumNumber(count))), ok());
        prop_assert_eq!(set_dash_array(world.state(true), (pen, out, EnumNumber(0))), Ok(status(Status::InvalidParameter)));
        for get in [get_dash_style, get_dash_count, get_dash_offset] {
            prop_assert_eq!(get(world.state(true), (pen, out)), ok());
            prop_assert_eq!(get(world.state(true), (pen, Va::new(0))), Ok(status(Status::InvalidParameter)));
        }
        let told = get_dash_array(world.state(true), (pen, out, EnumNumber(wanted)));
        prop_assert_eq!(told, Ok(status(if wanted <= count { Status::Ok } else { Status::InvalidParameter })));
    }

    #[test]
    fn a_pen_is_made_and_deleted(color: u32, width: u32, unit in 0_u32..8) {
        let width = Real::from_bits(width);
        let arguments = |out: u32| (Color(color), width, EnumNumber(unit), HandleOut::narrow(Va::new(out)));
        let mut world = World { made: 0, pens: BTreeMap::new(), brushes: BTreeMap::new(), caps: BTreeMap::new(), memory: Mapped::new(&[7; PLACES]) };
        prop_assert_eq!(create_pen(world.state(false), arguments(BASE)), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_pen(world.state(true), arguments(0)), Ok(status(Status::InvalidParameter)));
        let expected = Pen::of(Spec { color, width, unit });
        let unwritable = create_pen(world.state(true), arguments(1));
        prop_assert_eq!(unwritable, expected.as_ref().map_or(Ok(status(Status::InvalidParameter)), |_| Err(fault())));
        prop_assert!(world.pens.is_empty() && world.made == 0);
        let made = create_pen(world.state(true), arguments(BASE));
        if let Some(pen) = expected {
            prop_assert_eq!(made, Ok(status(Status::Ok)));
            let handle = GpPen(world.memory.read(BASE).unwrap_or(0));
            prop_assert_eq!(world.pens.get(&handle.0), Some(&pen));
            prop_assert_eq!(delete_pen(world.state(true), (GpPen(0),)), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(delete_pen(world.state(true), (handle,)), Ok(status(Status::Ok)));
            prop_assert_eq!(delete_pen(world.state(true), (handle,)), Err(Halt::Refused(GdiplusCase::UnknownObject.into())));
        } else {
            prop_assert_eq!(made, Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(world.memory.read(BASE), Some(0x0707_0707));
        }
        prop_assert!(world.pens.is_empty());
    }

    #[test]
    fn a_pen_is_read_and_changed(color: u32, width: u32, unit in 0_u32..9, next: u32) {
        let width = Real::from_bits(width);
        let mut world = World { made: 0, pens: BTreeMap::new(), brushes: BTreeMap::new(), caps: BTreeMap::new(), memory: Mapped::new(&[7; PLACES]) };
        prop_assert_eq!(create_pen(world.state(true), (Color(1), Real::ONE, EnumNumber(0), HandleOut::narrow(Va::new(BASE)))), Ok(status(Status::Ok)));
        let pen = GpPen(world.memory.read(BASE).unwrap_or(0));
        prop_assert_eq!(set_pen_color(world.state(true), (pen, Color(color))), Ok(status(Status::Ok)));
        prop_assert_eq!(set_pen_width(world.state(true), (pen, width)), Ok(status(Status::Ok)));
        let allowed = Pen::of(Spec { color, width, unit }).is_some();
        let set = set_pen_unit(world.state(true), (pen, EnumNumber(unit)));
        prop_assert_eq!(set, Ok(status(if allowed { Status::Ok } else { Status::InvalidParameter })));
        let out = BASE + 4;
        type Read = fn(State<'_>, (GpPen, Va)) -> Result<Answer, Halt>;
        let reads: [(Read, u32); 4] = [(get_pen_color, color), (get_pen_width, width.bits()), (get_pen_unit, if allowed { unit } else { 0 }), (get_pen_fill_type, 0)];
        for (read, expected) in reads {
            prop_assert_eq!(read(world.state(true), (pen, Va::new(out))), Ok(status(Status::Ok)));
            prop_assert_eq!(world.memory.read(out), Some(expected));
            prop_assert_eq!(read(world.state(true), (GpPen(0), Va::new(out))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(read(world.state(true), (pen, Va::new(0))), Ok(status(Status::InvalidParameter)));
        }
        prop_assert_eq!(clone_pen(world.state(true), (pen, HandleOut::narrow(Va::new(out)))), Ok(status(Status::Ok)));
        let copy = GpPen(world.memory.read(out).unwrap_or(0));
        prop_assert_ne!(copy.0, pen.0);
        prop_assert_eq!(set_pen_color(world.state(true), (pen, Color(next))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.pens.get(&copy.0).map(Pen::color), Some(color));
        prop_assert_eq!(clone_pen(world.state(true), (GpPen(0), HandleOut::narrow(Va::new(out)))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_pen(world.state(true), (pen, HandleOut::narrow(Va::new(0)))), Ok(status(Status::InvalidParameter)));
    }
}
