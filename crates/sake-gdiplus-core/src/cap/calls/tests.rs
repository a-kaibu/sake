//! 線の端の関数の性質: 替えた値が読み返せること、拒んだ呼び出しが何も変えないこと、引数の確かめの順。形の規則は `sake-gdiplus-rules` が確かめる。

use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_winapi::portable::HandleOut;
use proptest::prelude::*;

use super::*;
use crate::testing::{BASE, Mapped, PLACES};

const OUT: u32 = BASE + 4;
const SECOND: u32 = BASE + 8;

struct World {
    made: u32,
    caps: BTreeMap<u32, Cap>,
    paths: BTreeMap<u32, Path>,
    memory: Mapped,
}

impl World {
    fn new() -> Self {
        let paths = BTreeMap::from([(8001, Path::default())]);
        Self { made: 0, caps: BTreeMap::new(), paths, memory: Mapped::new(&[0; PLACES]) }
    }

    fn state(&mut self, running: bool) -> State<'_> {
        State { running, made: &mut self.made, caps: &mut self.caps, paths: &self.paths, guest: self.memory.guest(), arithmetic: Arithmetic::Nearest }
    }

    fn word(&self, at: u32) -> u32 {
        self.memory.read(at).unwrap_or(0xdead_beef)
    }

    fn arrow(&mut self, height: f32, width: f32, filled: u32) -> GpCap {
        let real = |value: f32| Real::from_bits(value.to_bits());
        let made = create_adjustable_arrow_cap(self.state(true), (real(height), real(width), Bool32(filled), HandleOut::narrow(Va::new(BASE))));
        assert_eq!(made, Ok(status(Status::Ok)));
        GpCap(self.word(BASE))
    }

    fn snapshot(&self) -> Vec<(u32, Cap)> {
        self.caps.iter().map(|(&handle, &cap)| (handle, cap)).collect()
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

fn refusal(case: GdiplusCase) -> Halt {
    Halt::Refused(case.into())
}

type Get = fn(State<'_>, (GpCap, Va)) -> Result<Answer, Halt>;

const GETTERS: [Get; 9] = [
    get_adjustable_arrow_cap_fill_state,
    get_adjustable_arrow_cap_height,
    get_adjustable_arrow_cap_middle_inset,
    get_adjustable_arrow_cap_width,
    get_custom_line_cap_base_cap,
    get_custom_line_cap_base_inset,
    get_custom_line_cap_stroke_join,
    get_custom_line_cap_type,
    get_custom_line_cap_width_scale,
];

fn bits() -> impl Strategy<Value = u32> {
    prop_oneof![prop::sample::select(vec![0.0_f32, 1.0, 2.5, -1.0, f32::NAN]).prop_map(f32::to_bits), any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_value_written_is_read_back(value in bits(), filled: u32) {
        type Set = fn(State<'_>, (GpCap, Real)) -> Result<Answer, Halt>;
        let pairs: [(Set, Get); 5] = [
            (set_adjustable_arrow_cap_height, get_adjustable_arrow_cap_height),
            (set_adjustable_arrow_cap_width, get_adjustable_arrow_cap_width),
            (set_adjustable_arrow_cap_middle_inset, get_adjustable_arrow_cap_middle_inset),
            (set_custom_line_cap_base_inset, get_custom_line_cap_base_inset),
            (set_custom_line_cap_width_scale, get_custom_line_cap_width_scale),
        ];
        for (set, get) in pairs {
            let mut world = World::new();
            let cap = world.arrow(2.0, 3.0, 1);
            prop_assert_eq!(set(world.state(true), (cap, Real::from_bits(value))), Ok(status(Status::Ok)));
            prop_assert_eq!(get(world.state(true), (cap, Va::new(OUT))), Ok(status(Status::Ok)));
            let found = world.word(OUT);
            prop_assert!(found == value || (f32::from_bits(found).is_nan() && f32::from_bits(value).is_nan()) || f32::from_bits(found) == f32::from_bits(value));
            prop_assert_eq!(set(world.state(true), (GpCap(0), Real::from_bits(value))), Ok(status(Status::InvalidParameter)));
        }
        let mut world = World::new();
        let cap = world.arrow(2.0, 3.0, 1);
        prop_assert_eq!(set_adjustable_arrow_cap_fill_state(world.state(true), (cap, Bool32(filled))), Ok(status(Status::Ok)));
        prop_assert_eq!(get_adjustable_arrow_cap_fill_state(world.state(true), (cap, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), filled);
        prop_assert_eq!(set_custom_line_cap_stroke_join(world.state(true), (cap, EnumNumber(filled))), Ok(status(Status::Ok)));
        prop_assert_eq!(get_custom_line_cap_stroke_join(world.state(true), (cap, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), filled);
    }

    #[test]
    fn line_caps_are_numbered_or_refused(base in 0_u32..6, start in 0_u32..6, end in 0_u32..6) {
        let mut world = World::new();
        let cap = world.arrow(2.0, 3.0, 1);
        let before = world.snapshot();
        let answered = set_custom_line_cap_base_cap(world.state(true), (cap, EnumNumber(base)));
        prop_assert_eq!(answered, Ok(status(if base < 4 { Status::Ok } else { Status::InvalidParameter })));
        if base >= 4 {
            prop_assert_eq!(world.snapshot(), before);
        } else {
            prop_assert_eq!(get_custom_line_cap_base_cap(world.state(true), (cap, Va::new(OUT))), Ok(status(Status::Ok)));
            prop_assert_eq!(world.word(OUT), base);
        }
        let before = world.snapshot();
        let answered = set_custom_line_cap_stroke_caps(world.state(true), (cap, EnumNumber(start), EnumNumber(end)));
        let valid = start < 4 && end < 4;
        prop_assert_eq!(answered, Ok(status(if valid { Status::Ok } else { Status::InvalidParameter })));
        if valid {
            let got = get_custom_line_cap_stroke_caps(world.state(true), (cap, Va::new(OUT), Va::new(SECOND)));
            prop_assert_eq!(got, Ok(status(Status::Ok)));
            prop_assert_eq!((world.word(OUT), world.word(SECOND)), (start, end));
        } else {
            prop_assert_eq!(world.snapshot(), before);
        }
        for (first, second) in [(0, SECOND), (OUT, 0)] {
            let got = get_custom_line_cap_stroke_caps(world.state(true), (cap, Va::new(first), Va::new(second)));
            prop_assert_eq!(got, Ok(status(Status::InvalidParameter)));
        }
    }

    #[test]
    fn a_cap_from_paths_is_not_an_arrow(running: bool, base: u32, inset in bits(), known: bool) {
        let mut world = World::new();
        let path = GpPath(if known { 8001 } else { 8008 });
        let args = (path, GpPath(0), EnumNumber(base), Real::from_bits(inset), HandleOut::narrow(Va::new(OUT)));
        let made = create_custom_line_cap(world.state(running), args);
        if !running {
            prop_assert_eq!(made, Ok(status(Status::NotInitialized)));
        } else if !known {
            prop_assert_eq!(made, Err(refusal(GdiplusCase::UnknownObject)));
        } else if made == Ok(status(Status::Ok)) {
            let cap = GpCap(world.word(OUT));
            prop_assert_eq!(get_custom_line_cap_type(world.state(true), (cap, Va::new(OUT))), Ok(status(Status::Ok)));
            prop_assert_eq!(world.word(OUT), 0);
            for get in [get_adjustable_arrow_cap_height, get_adjustable_arrow_cap_width] {
                prop_assert_eq!(get(world.state(true), (cap, Va::new(OUT))), Err(refusal(GdiplusCase::NotAnArrow)));
            }
            let set = set_adjustable_arrow_cap_height(world.state(true), (cap, Real::from_bits(inset)));
            prop_assert_eq!(set, Err(refusal(GdiplusCase::NotAnArrow)));
        } else {
            prop_assert!(world.caps.is_empty());
        }
        let both_null = (GpPath(0), GpPath(0), EnumNumber(base), Real::from_bits(inset), HandleOut::narrow(Va::new(OUT)));
        if running {
            prop_assert_eq!(create_custom_line_cap(world.state(true), both_null), Ok(status(Status::InvalidParameter)));
        }
        let no_out = (path, GpPath(0), EnumNumber(base), Real::from_bits(inset), HandleOut::narrow(Va::new(0)));
        let expected = if running { Status::InvalidParameter } else { Status::NotInitialized };
        prop_assert_eq!(create_custom_line_cap(world.state(running), no_out), Ok(status(expected)));
        let arrow = create_adjustable_arrow_cap(world.state(running), (Real::ZERO, Real::ZERO, Bool32(base), HandleOut::narrow(Va::new(0))));
        prop_assert_eq!(arrow, Ok(status(expected)));
    }

    #[test]
    fn copies_and_deletes_keep_the_other_caps(
        filled in 0_u32..2,
        height in prop_oneof![Just(0.0_f32), 0.0_f32..8.0],
        width in prop_oneof![Just(0.0_f32), 0.0_f32..8.0],
    ) {
        let mut world = World::new();
        let cap = world.arrow(height, width, filled);
        world.memory.put(OUT, &[7; 4]).unwrap_or_default();
        let copied = clone_custom_line_cap(world.state(true), (cap, HandleOut::narrow(Va::new(OUT))));
        let original = world.caps.get(&cap.0).copied();
        let expected = original.and_then(|cap| cap.copied(Arithmetic::Nearest));
        if let Some(expected) = expected {
            prop_assert_eq!(copied, Ok(status(Status::Ok)));
            let copy = GpCap(world.word(OUT));
            prop_assert!(copy != cap);
            prop_assert_eq!(world.caps.get(&copy.0), Some(&expected));
            prop_assert_eq!(delete_custom_line_cap(world.state(true), (copy,)), Ok(status(Status::Ok)));
            prop_assert_eq!(delete_custom_line_cap(world.state(true), (copy,)), Err(refusal(GdiplusCase::UnknownObject)));
        } else {
            prop_assert_eq!(copied, Ok(status(Status::NotImplemented)));
            prop_assert_eq!(world.word(OUT), 0);
        }
        prop_assert!(world.caps.contains_key(&cap.0));
        prop_assert_eq!(delete_custom_line_cap(world.state(true), (GpCap(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(clone_custom_line_cap(world.state(true), (GpCap(0), HandleOut::narrow(Va::new(OUT)))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn getters_refuse_null_and_unknown_caps(unknown in 1_u32..100) {
        for get in GETTERS {
            let mut world = World::new();
            prop_assert_eq!(get(world.state(true), (GpCap(0), Va::new(OUT))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(get(world.state(true), (GpCap(unknown), Va::new(0))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(get(world.state(true), (GpCap(unknown), Va::new(OUT))), Err(refusal(GdiplusCase::UnknownObject)));
        }
    }
}
