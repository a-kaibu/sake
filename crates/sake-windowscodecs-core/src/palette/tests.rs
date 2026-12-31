
use proptest::prelude::*;
use sake_image::Palette;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Bool32, ComObject, DataLength, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::testing::word;
use crate::cases::WindowscodecsCase;

/// 二つのパレットの物。
const FIRST: ComObject = ComObject(0x1000);
const SECOND: ComObject = ComObject(0x2000);
/// 色の並び、出力先、書いた数。
const COLORS: u32 = 0x3000;
const OUT: u32 = 0x4000;
const COUNT: u32 = 0x5000;
/// E_INVALIDARG。
const INVALID: u32 = 0x8007_0057;

#[derive(Default)]
struct Held(BTreeMap<u32, Palette>);

impl Palettes for Held {
    fn palette(&self, at: u32) -> Option<&Palette> {
        self.0.get(&at)
    }

    fn palette_mut(&mut self, at: u32) -> Option<&mut Palette> {
        self.0.get_mut(&at)
    }
}

struct World {
    palettes: Held,
    memory: BTreeMap<u32, u8>,
}

impl World {
    fn new() -> Self {
        let palettes = Held([FIRST.0, SECOND.0].into_iter().map(|at| (at, Palette::default())).collect());
        let mut memory = BTreeMap::new();
        for at in (COLORS..COLORS + 0x500).chain(OUT..OUT + 0x500).chain(COUNT..COUNT + 4) {
            memory.insert(at, 0);
        }
        Self { palettes, memory }
    }

    fn call(&mut self, call: impl FnOnce(State<'_>) -> Result<Answer, Halt>) -> Result<u32, Halt> {
        let guest = Guest::sole(&mut self.memory);
        call(State { palettes: &mut self.palettes, guest }).map(|answer| answer.value)
    }

    fn told(&mut self, call: fn(State<'_>, (ComObject, Va)) -> Result<Answer, Halt>, this: ComObject) -> u32 {
        assert_eq!(self.call(|state| call(state, (this, Va::new(OUT)))).unwrap(), 0);
        word(&self.memory, OUT)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 渡した色の列は、写したパレットから求めた数まで同じ順で戻る。
    #[test]
    fn custom_colors_come_back(colors in prop::collection::vec(any::<u32>(), 0..=256), room in 0_u32..300) {
        let mut world = World::new();
        for (at, color) in (0_u32..).zip(&colors) {
            for (i, byte) in (0..).zip(color.to_le_bytes()) {
                world.memory.insert(COLORS.wrapping_add(at.wrapping_mul(4)).wrapping_add(i), byte);
            }
        }
        let len = u32::try_from(colors.len()).unwrap();
        prop_assert_eq!(world.call(|state| initialize_custom(state, (FIRST, Va::new(COLORS), DataLength(len)))).unwrap(), 0);
        prop_assert_eq!(world.call(|state| initialize_from_palette(state, (SECOND, FIRST))).unwrap(), 0);
        prop_assert_eq!(world.told(get_color_count, SECOND), len);
        prop_assert_eq!(world.told(get_type, SECOND), 0);
        let alpha = u32::from(colors.iter().any(|color| color >> 24 != 0xff));
        prop_assert_eq!(world.told(has_alpha, SECOND), alpha);
        let answered = world.call(|state| get_colors(state, (SECOND, DataLength(room), Va::new(OUT), Va::new(COUNT)))).unwrap();
        prop_assert_eq!(answered, 0);
        let written = len.min(room);
        prop_assert_eq!(word(&world.memory, COUNT), written);
        for (at, color) in (0..written).zip(&colors) {
            prop_assert_eq!(word(&world.memory, OUT.wrapping_add(at.wrapping_mul(4))), *color);
        }
    }

    /// 決まったパレットは 2〜12 の番号だけで、番号に戻る。
    #[test]
    fn predefined_palettes_keep_their_number(number in prop_oneof![0_u32..16, any::<u32>()], transparent in 0_u32..2) {
        let mut world = World::new();
        let answered = world.call(|state| initialize_predefined(state, (FIRST, EnumNumber(number), Bool32(transparent)))).unwrap();
        if (2..=12).contains(&number) {
            prop_assert_eq!(answered, 0);
            prop_assert_eq!(world.told(get_type, FIRST), number);
            if transparent == 0 {
                prop_assert_eq!(world.told(is_black_white, FIRST), u32::from(number == 2));
            }
            if (10..=12).contains(&number) && transparent == 0 {
                prop_assert_eq!(world.told(is_grayscale, FIRST), 1);
            }
        } else {
            prop_assert_eq!(answered, INVALID);
        }
    }
}

/// NULL の引数は E_INVALIDARG で、中身は変わらない。
#[test]
fn null_pointers_are_invalid_arguments() {
    let mut world = World::new();
    assert_eq!(world.call(|state| get_type(state, (FIRST, Va::new(0)))).unwrap(), INVALID);
    assert_eq!(world.call(|state| get_colors(state, (FIRST, DataLength(1), Va::new(0), Va::new(COUNT)))).unwrap(), INVALID);
    assert_eq!(world.call(|state| get_colors(state, (FIRST, DataLength(1), Va::new(OUT), Va::new(0)))).unwrap(), INVALID);
    assert_eq!(world.call(|state| initialize_from_palette(state, (FIRST, ComObject(0)))).unwrap(), INVALID);
    assert_eq!(world.call(|state| initialize_custom(state, (FIRST, Va::new(0), DataLength(1)))).unwrap(), INVALID);
    assert_eq!(world.call(|state| initialize_custom(state, (FIRST, Va::new(COLORS), DataLength(257)))).unwrap(), INVALID);
}

/// パレットでない物は止まる。
#[test]
fn other_objects_stop() {
    let mut world = World::new();
    let other = ComObject(0x9000);
    let stopped = Err(Halt::Refused(WindowscodecsCase::NotWicObject.into()));
    assert_eq!(world.call(|state| get_type(state, (other, Va::new(OUT)))), stopped);
    assert_eq!(world.call(|state| initialize_from_palette(state, (other, FIRST))), stopped);
    assert_eq!(world.call(|state| initialize_predefined(state, (other, EnumNumber(2), Bool32(0)))), stopped);
}

proptest! {
    #[test]
    fn picked_colors_fit_the_count(pixels in prop::collection::vec(any::<[u8; 4]>(), 1..32), count in 2_usize..16) {
        let bytes: Vec<u8> = pixels.iter().flatten().copied().collect();
        let width = u32::try_from(pixels.len()).unwrap();
        let picked = picked(sake_image::Format::Bgra32, None, width, &bytes, count, false).unwrap();
        prop_assert!(picked.colors().len() <= count);
    }
}
