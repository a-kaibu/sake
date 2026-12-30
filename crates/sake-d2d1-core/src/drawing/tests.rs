use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::form::Format;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, EnumNumber, Offset};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::cases::D2d1Case;
use crate::state::State;
use crate::tests::{put, words};

/// 番地 1 にだけ描画先がある。
#[derive(Clone)]
struct One {
    state: State,
    facts: Facts,
}

impl Targets for One {
    fn facts(&self, at: u32) -> Option<Facts> {
        (at == 1).then_some(self.facts)
    }

    fn state(&mut self, at: u32) -> Option<&mut State> {
        (at == 1).then_some(&mut self.state)
    }

    fn dots(&mut self, at: u32) -> Option<&mut [Real; 2]> {
        (at == 1).then_some(&mut self.facts.dots)
    }
}

/// ゲストの置き場の始めと長さ。
const BASE: u32 = 0x100;
const LENGTH: u32 = 0x80;

struct World {
    one: One,
    memory: BTreeMap<u32, u8>,
}

fn world(kind: Option<u32>, pixels: [u32; 2], dots: [u32; 2]) -> World {
    let facts = Facts { kind, format: Format { code: 87, alpha: 1 }, pixels, dots: dots.map(Real::from_bits) };
    let state = State::new([0; 12]);
    World { one: One { state, facts }, memory: (BASE..BASE.wrapping_add(LENGTH)).map(|at| (at, 0xEE)).collect() }
}

impl World {
    fn drawing(&mut self) -> Drawing<'_> {
        Drawing { targets: &mut self.one, guest: Guest::sole(&mut self.memory) }
    }

    fn put(&mut self, at: u32, words: &[u32]) {
        put(&mut self.memory, at, words);
    }

    fn word(&mut self, at: u32) -> u32 {
        words(&mut self.memory, at, 1)[0]
    }
}

fn refusal(case: D2d1Case) -> Result<Answer, Halt> {
    Err(Halt::Refused(case.into()))
}

proptest! {
    #[test]
    fn other_objects_stop(this in 2u32..9) {
        let mut world = world(Some(1), [1, 1], [0, 0]);
        prop_assert_eq!(set_antialias_mode(world.drawing(), (ComObject(this), EnumNumber(1))), refusal(D2d1Case::NotObject));
        prop_assert_eq!(get_pixel_size(world.drawing(), (ComObject(this), Va::new(BASE))), refusal(D2d1Case::NotObject));
        prop_assert_eq!(set_dpi(world.drawing(), (ComObject(this), Real::ONE, Real::ONE)), refusal(D2d1Case::NotObject));
    }

    #[test]
    fn matrices_round_trip(matrix in any::<[u32; 6]>()) {
        let mut world = world(None, [1, 1], [0, 0]);
        world.put(BASE, &matrix);
        prop_assert_eq!(set_transform(world.drawing(), (ComObject(1), Va::new(BASE))), Ok(Answer::new(0)));
        prop_assert_eq!(get_transform(world.drawing(), (ComObject(1), Va::new(0x140))), Ok(Answer::new(0)));
        for (at, word) in (0u32..).zip(matrix) {
            prop_assert_eq!(world.word((0x140u32).wrapping_add(at.wrapping_mul(4))), word);
        }
        prop_assert_eq!(set_transform(world.drawing(), (ComObject(1), Va::new(0))), refusal(D2d1Case::NullPointer));
        prop_assert_eq!(get_transform(world.drawing(), (ComObject(1), Va::new(0))), refusal(D2d1Case::NullPointer));
    }

    #[test]
    fn modes_keep_known_numbers(modes in prop::collection::vec((any::<bool>(), 0u32..6), 0..12)) {
        let mut world = world(None, [1, 1], [0, 0]);
        let (mut smoothing, mut text) = (0, 0);
        for (lettering, mode) in modes {
            let call = if lettering { set_text_antialias_mode } else { set_antialias_mode };
            prop_assert_eq!(call(world.drawing(), (ComObject(1), EnumNumber(mode))), Ok(Answer::new(0)));
            if lettering && mode < 4 { text = mode; }
            if !lettering && mode < 2 { smoothing = mode; }
            prop_assert_eq!(get_antialias_mode(world.drawing(), (ComObject(1),)), Ok(Answer::new(smoothing)));
            prop_assert_eq!(get_text_antialias_mode(world.drawing(), (ComObject(1),)), Ok(Answer::new(text)));
        }
    }

    #[test]
    fn tags_round_trip(tags in any::<[u32; 4]>(), first in any::<bool>(), second in any::<bool>()) {
        let mut world = world(None, [1, 1], [0, 0]);
        let [a, b, c, d] = tags.map(Offset);
        prop_assert_eq!(set_tags(world.drawing(), (ComObject(1), a, b, c, d)), Ok(Answer::new(0)));
        let outs = [(first, BASE), (second, 0x110)];
        let [x, y] = outs.map(|(asked, at)| Va::new(if asked { at } else { 0 }));
        prop_assert_eq!(get_tags(world.drawing(), (ComObject(1), x, y)), Ok(Answer::new(0)));
        for ((asked, at), tag) in outs.into_iter().zip([[tags[0], tags[1]], [tags[2], tags[3]]]) {
            let held = if asked { tag } else { [0xEEEE_EEEE; 2] };
            prop_assert_eq!([world.word(at), world.word(at.wrapping_add(4))], held);
        }
    }

    #[test]
    fn facts_are_answered(width in 0u32..5000, height in 0u32..5000, dots in prop::sample::select(vec![48.0f32, 96.0, 144.0])) {
        let mut world = world(None, [width, height], [dots.to_bits(), 96.0f32.to_bits()]);
        let at = Va::new(BASE);
        prop_assert_eq!(get_pixel_size(world.drawing(), (ComObject(1), at)), Ok(Answer::new(BASE)));
        prop_assert_eq!([world.word(BASE), world.word(0x104)], [width, height]);
        prop_assert_eq!(get_size(world.drawing(), (ComObject(1), at)), Ok(Answer::new(BASE)));
        let shown = [world.word(BASE), world.word(0x104)].map(f32::from_bits);
        let count = |value: u32| f32::from(u16::try_from(value).unwrap_or(u16::MAX));
        let wanted = [count(width) * 96.0 / dots, count(height)];
        prop_assert_eq!(shown, wanted);
        prop_assert_eq!(get_pixel_format(world.drawing(), (ComObject(1), at)), Ok(Answer::new(BASE)));
        prop_assert_eq!([world.word(BASE), world.word(0x104)], [87, 1]);
        prop_assert_eq!(get_dpi(world.drawing(), (ComObject(1), at, Va::new(0x104))), Ok(Answer::new(0)));
        prop_assert_eq!([world.word(BASE), world.word(0x104)], [dots.to_bits(), 96.0f32.to_bits()]);
        prop_assert_eq!(get_dpi(world.drawing(), (ComObject(1), at, Va::new(0))), refusal(D2d1Case::NullPointer));
        prop_assert_eq!(get_maximum_bitmap_size(world.drawing(), (ComObject(1),)), Ok(Answer::new(0x0080_0000)));
    }

    #[test]
    fn answers_are_written_whole(short in 1u32..8) {
        let mut world = world(None, [3, 4], [0, 0]);
        let out = Va::new(0x180u32.wrapping_sub(short));
        prop_assert!(matches!(get_pixel_size(world.drawing(), (ComObject(1), out)), Err(Halt::Fault(_))));
        prop_assert!((out.get()..0x180).all(|at| world.memory.get(&at) == Some(&0xEE)));
    }

    #[test]
    fn only_positive_dots_are_taken(across in -2i8..3, down in -2i8..3) {
        let mut world = world(None, [1, 1], [50.0f32.to_bits(), 60.0f32.to_bits()]);
        let asked = [across, down].map(|value| Real::from_bits(f32::from(value).to_bits()));
        prop_assert_eq!(set_dpi(world.drawing(), (ComObject(1), asked[0], asked[1])), Ok(Answer::new(0)));
        let held = world.one.facts.dots.map(|dots| f32::from_bits(dots.bits()));
        let wanted = match (across, down) {
            (0, 0) => [96.0, 96.0],
            (a, d) if a > 0 && d > 0 => [f32::from(a), f32::from(d)],
            _ => [50.0, 60.0],
        };
        prop_assert_eq!(held, wanted);
    }

    #[test]
    fn support_follows_the_shape(asked in (0u32..4, prop::sample::select(vec![0u32, 87, 28]), 0u32..4), held in prop::option::of(0u32..3), extra in prop::sample::select(vec![0u32, 1])) {
        let mut world = world(held, [1, 1], [0, 0]);
        world.put(BASE, &[asked.0, asked.1, asked.2, 0, 0, extra, 0]);
        let answer = is_supported(world.drawing(), (ComObject(1), Va::new(BASE)));
        match held {
            Some(held) if extra == 0 => {
                let held = if held == 0 { 2 } else { held };
                let fits = (asked.0 == 0 || asked.0 == held) && (asked.1 == 0 || asked.1 == 87) && (asked.2 == 0 || asked.2 == 1);
                prop_assert_eq!(answer, Ok(Answer::new(u32::from(fits))));
            }
            _ => prop_assert_eq!(answer, refusal(D2d1Case::UnmeasuredSupport)),
        }
        prop_assert_eq!(is_supported(world.drawing(), (ComObject(1), Va::new(0))), refusal(D2d1Case::NullPointer));
    }
}

#[test]
fn refusals_have_their_codes() {
    assert_eq!(hresult(crate::Refused::Argument), Ok(0x8007_0057));
    assert_eq!(hresult(crate::Refused::PixelFormat), Ok(0x8898_2F80));
    assert_eq!(hresult(crate::Refused::Memory), Ok(0x8007_000E));
}

proptest! {
    #[test]
    fn only_the_top_bit_fails(result in any::<u32>()) {
        prop_assert_eq!(succeeded(result).is_ok(), result < 0x8000_0000);
    }
}
