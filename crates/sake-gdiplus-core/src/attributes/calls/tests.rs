//! `ImageAttributes` の関数の性質: 引数の確かめの順と、拒んだ呼び出しが何も変えないこと。色の変え方は `sake-gdiplus-rules` が確かめる。

use proptest::prelude::*;

use super::*;
use sake_winapi::portable::HandleOut;
use crate::testing::{BASE, Mapped, PLACES, fault};

const OUT: u32 = BASE;
const MATRIX: u32 = BASE + 16;
const GRAY: u32 = BASE + 128;

struct World {
    made: u32,
    attributes: BTreeMap<u32, Attributes>,
    memory: Mapped,
}

impl World {
    /// 番号 5 の何も指定していない属性と、`MATRIX` と `GRAY` に別々の行列を持つ。
    fn new() -> Self {
        let mut memory = Mapped::new(&[0; PLACES]);
        for (at, value) in [(MATRIX, 1.0_f32), (GRAY, 2.0)] {
            assert!(memory.put_words(at, &[value.to_bits(); 25]).is_some());
        }
        Self { made: 0, attributes: BTreeMap::from([(5, Attributes::default())]), memory }
    }

    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, attributes: &mut self.attributes, guest: self.memory.guest() }
    }

    fn held(&self, handle: u32) -> Option<String> {
        self.attributes.get(&handle).map(|held| format!("{held:?}"))
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

fn unknown() -> Halt {
    Halt::Refused(GdiplusCase::UnknownObject.into())
}

const HELD: GpAttributes = GpAttributes(5);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn attributes_are_made_copied_and_disposed(mode in 0_u32..6, color: u32) {
        let mut world = World::new();
        prop_assert_eq!(create_image_attributes(world.state(false), (HandleOut::narrow(Va::new(OUT)),)), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_image_attributes(world.state(true), (HandleOut::narrow(Va::new(0)),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(create_image_attributes(world.state(true), (HandleOut::narrow(Va::new(1)),)), Err(fault()));
        prop_assert!(world.attributes.len() == 1 && world.made == 0);
        prop_assert_eq!(create_image_attributes(world.state(true), (HandleOut::narrow(Va::new(OUT)),)), Ok(status(Status::Ok)));
        let made = world.memory.read(OUT).unwrap_or(0);
        prop_assert_eq!(world.held(made), Some(format!("{:?}", Attributes::default())));

        prop_assert_eq!(set_image_attributes_wrap_mode(world.state(true), (HELD, EnumNumber(mode), Color(color), Bool32(1))), Ok(status(Status::Ok)));
        prop_assert_eq!(clone_image_attributes(world.state(true), (HELD, HandleOut::narrow(Va::new(0)))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_image_attributes(world.state(true), (GpAttributes(0), HandleOut::narrow(Va::new(OUT)))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_image_attributes(world.state(true), (HELD, HandleOut::narrow(Va::new(OUT)))), Ok(status(Status::Ok)));
        let copy = world.memory.read(OUT).unwrap_or(0);
        prop_assert_ne!(copy, made);
        prop_assert_eq!(world.held(copy), world.held(HELD.0));

        prop_assert_eq!(dispose_image_attributes(world.state(true), (GpAttributes(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(dispose_image_attributes(world.state(true), (HELD,)), Ok(status(Status::Ok)));
        prop_assert_eq!(dispose_image_attributes(world.state(true), (HELD,)), Err(unknown()));
        prop_assert_eq!(world.attributes.len(), 2);
    }

    #[test]
    fn a_color_matrix_is_checked_and_kept(kind in 0_u32..7, enable in 0_u32..2, color: bool, gray: bool, flags in 0_u32..4) {
        let mut world = World::new();
        let pick = |present: bool, at: u32| Va::new(if present { at } else { 0 });
        let arguments = (HELD, EnumNumber(kind), Bool32(enable), pick(color, MATRIX), pick(gray, GRAY), EnumNumber(flags));
        let mut expected = Attributes::default();
        let refused = kind > LAST_TYPE || (enable != 0 && (!color || flags > ALT_GRAY || (flags == ALT_GRAY && !gray)));
        if !refused {
            let matrix = [Real::from_bits(1.0_f32.to_bits()); 25];
            let other = if flags == ALT_GRAY { [Real::from_bits(2.0_f32.to_bits()); 25] } else { matrix };
            expected.set(kind, Change::Matrix((enable != 0).then_some(Matrixed { matrix, gray: other, flags })));
        }
        let found = set_image_attributes_color_matrix(world.state(true), arguments);
        prop_assert_eq!(found, Ok(status(if refused { Status::InvalidParameter } else { Status::Ok })));
        prop_assert_eq!(world.held(HELD.0), Some(format!("{expected:?}")));

        let (attributes, kind, enable, color, gray, flags) = arguments;
        prop_assert_eq!(set_image_attributes_color_matrix(world.state(true), (GpAttributes(0), kind, enable, color, gray, flags)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(set_image_attributes_color_matrix(world.state(true), (GpAttributes(6), kind, enable, color, gray, flags)), Err(unknown()));
        let unreadable = set_image_attributes_color_matrix(world.state(true), (attributes, EnumNumber(0), Bool32(1), Va::new(1), gray, EnumNumber(0)));
        prop_assert_eq!(unreadable, Err(fault()));
        prop_assert!(world.memory.put_words(MATRIX, &[f32::INFINITY.to_bits()]).is_some());
        let infinite = set_image_attributes_color_matrix(world.state(true), (attributes, EnumNumber(0), Bool32(1), Va::new(MATRIX), gray, EnumNumber(0)));
        prop_assert_eq!(infinite, Err(Halt::Refused(GdiplusCase::ColorMatrixNumber.into())));
        prop_assert_eq!(world.held(HELD.0), Some(format!("{expected:?}")));
    }

    #[test]
    fn color_keys_must_be_ordered(kind in 0_u32..7, enable in 0_u32..2, low: u32, high: u32, mode: u32) {
        let mut world = World::new();
        let key = ColorKey { low, high };
        let refused = kind > LAST_TYPE || (enable != 0 && !key.ordered());
        let mut expected = Attributes::default();
        if !refused {
            expected.set(kind, Change::Key((enable != 0).then_some(key)));
        }
        let found = set_image_attributes_color_keys(world.state(true), (HELD, EnumNumber(kind), Bool32(enable), Color(low), Color(high)));
        prop_assert_eq!(found, Ok(status(if refused { Status::InvalidParameter } else { Status::Ok })));
        prop_assert_eq!(world.held(HELD.0), Some(format!("{expected:?}")));
        prop_assert_eq!(set_image_attributes_color_keys(world.state(true), (GpAttributes(0), EnumNumber(kind), Bool32(enable), Color(low), Color(high))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(set_image_attributes_wrap_mode(world.state(true), (GpAttributes(0), EnumNumber(mode), Color(low), Bool32(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(set_image_attributes_wrap_mode(world.state(true), (HELD, EnumNumber(mode), Color(low), Bool32(0))), Ok(status(Status::Ok)));
        expected.wrap = Some(Wrap { mode, color: low });
        prop_assert_eq!(world.held(HELD.0), Some(format!("{expected:?}")));
    }
}
