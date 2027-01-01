use crate::error::GlError;
use crate::names::Side;

use super::{Buffers, DESCRIPTOR_LEN, Depth, Kind, List, Number, Wanted};

const GOLDEN: &str = include_str!("../../../../guest/pixfmt.golden");

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text.strip_prefix("0x").unwrap(), 16).unwrap()
}

#[test]
fn the_table_is_the_measured_one() {
    let measured = GOLDEN.lines().filter_map(|line| line.strip_prefix("format."));
    let ours = Number::all().map(|number| {
        let words = number.format().descriptor().as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect::<Vec<_>>();
        (number.get(), words)
    });
    let measured = measured.map(|line| {
        let mut words = line.split(' ').map(hex);
        (words.next().unwrap(), words.collect::<Vec<_>>())
    });
    assert!(measured.eq(ours));
}

/// 求めの 40 バイトの欄の名前。`choose.<欄>.<値>` は、その欄だけを変えた答え。
const FIELDS: [&str; 20] = [
    "type", "color", "red", "red_shift", "green", "green_shift", "blue", "blue_shift", "alpha", "alpha_shift", "accum", "accum_red",
    "accum_green", "accum_blue", "accum_alpha", "depth", "stencil", "aux", "layer", "reserved",
];

/// ゲストの `choose.<名前>.<値>` の求め。求めを変えない行 (DC だけが違う) は元の求め。
fn wanted(name: &str, value: u32) -> [u8; DESCRIPTOR_LEN] {
    let mut want = [0; DESCRIPTOR_LEN];
    want[0] = 40;
    want[2] = 1;
    want[4] = 0x24;
    want[9] = 24;
    want[23] = 16;
    if let Some((slot, _)) = want[8..].iter_mut().zip(FIELDS).find(|(_, field)| *field == name) {
        *slot = value.to_le_bytes()[0];
        return want;
    }
    match name {
        "base" | "screen" | "memory" | "dib" => {}
        "size" => want[..2].copy_from_slice(&value.to_le_bytes()[..2]),
        "version" => want[2..4].copy_from_slice(&value.to_le_bytes()[..2]),
        "flags" => want[4..8].copy_from_slice(&value.to_le_bytes()),
        "index_flags" => {
            want[4..8].copy_from_slice(&value.to_le_bytes());
            want[8] = 1;
            want[9] = 8;
        }
        "mask" => want[28..].as_chunks_mut::<4>().0[usize::try_from(value).unwrap()].fill(0xFF),
        "zero" => want.fill(0),
        "ones" => want.fill(0xFF),
        // 描く先・色・奥行き・(二枚の面、アルファ、累積) のバイト。
        "grid" => {
            let [other, depth, color, target] = value.to_le_bytes();
            want[4] = 0x20 | [0, 4, 8][usize::from(target)] | (other & 1);
            want[9] = color;
            want[16] = if other & 2 == 0 { 0 } else { 8 };
            want[18] = if other & 4 == 0 { 0 } else { 32 };
            want[23] = depth;
        }
        other => panic!("知らない求め {other}"),
    }
    want
}

#[test]
fn the_measured_choices_follow() {
    let mut seen = 0;
    for line in GOLDEN.lines().filter_map(|line| line.strip_prefix("choose.")) {
        let (key, rest) = line.split_once('=').unwrap();
        let (name, value) = key.split_once('.').unwrap();
        if matches!(name, "null" | "not_dc") {
            continue;
        }
        assert_eq!(Wanted::read(&wanted(name, hex(value))).choose().get(), hex(rest.split(' ').next().unwrap()), "{line}");
        seen += 1;
    }
    assert_eq!(seen, 703);
}

/// `ask` がそのまま答える面の語。
fn words(ask: impl Fn(Side) -> Result<Side, GlError>) -> Vec<u32> {
    Side::ALL.iter().filter(|side| ask(**side) == Ok(**side)).map(|side| side.word()).collect()
}

#[test]
fn sides_follow_the_buffers() {
    let [single, double] = [1, 3].map(|number| Number::new(number).unwrap().format());
    assert_eq!([single.shown(), double.shown()], [Side::Front, Side::Back]);
    assert_eq!(words(|side| single.drawn(side)), [0, 0x400, 0x404, 0x406, 0x408]);
    assert_eq!(words(|side| double.drawn(side)), [0, 0x400, 0x402, 0x404, 0x405, 0x406, 0x408]);
    assert_eq!(words(|side| single.read(side)), [0x400, 0x404, 0x406]);
    assert_eq!(words(|side| double.read(side)), [0x400, 0x402, 0x404, 0x405, 0x406]);
    assert_eq!([Side::None, Side::FrontAndBack, Side::Back].map(|side| single.read(side)), [Err(GlError::InvalidEnum), Err(GlError::InvalidEnum), Err(GlError::InvalidOperation)]);
}

#[test]
fn indexes_have_at_most_eight_bits() {
    let formats = [1, 9, 13, 19, 25, 29, 31, 36].map(|number| Number::new(number).unwrap().format());
    assert_eq!(formats.map(|format| (format.index_bits(), format.index_mask())), [(8, 0xff), (8, 0xff), (8, 0xff), (8, 0xff), (8, 0xff), (8, 0xff), (4, 0xf), (4, 0xf)]);
}

#[test]
fn clear_indexes_are_fixed_point() {
    let format = Number::new(9).unwrap().format();
    assert_eq!([3.72, -300.0, -0.09, 0.03, 4095.97, 1e30].map(|index| format.held_index(index)), [3.6875, 212.0, 255.9375, 0.0, 255.9375, 0.0]);
    assert_eq!([20.5, -1.0].map(|index| Number::new(36).unwrap().format().held_index(index)), [4.5, 15.0]);
}

#[test]
fn indexes_wrap_at_the_size_of_the_palette() {
    let [eight, four] = [9, 36].map(|number| Number::new(number).unwrap().format());
    assert_eq!([0.0, 7.25, 255.5, 256.0, 1000.25, -0.25, -1.0, -256.0, -300.25].map(|index| eight.wrapped_index(index)), [0.0, 7.25, 255.5, 0.0, 232.25, 255.75, 255.0, 0.0, 211.75]);
    assert_eq!([7.25, 255.5, 300.7, 1000.25, -0.25, -1.0, -300.25].map(|index| four.wrapped_index(index)), [7.25, 15.5, 12.700_012, 8.25, 15.75, 15.0, 3.75]);
    for format in [eight, four] {
        assert_eq!([1e10, -1e10].map(|index| format.wrapped_index(index)), [12_147_483_648.0, -7_852_516_352.0]);
    }
}

#[test]
fn driver_numbers_follow_the_measured_list() {
    assert_eq!([List::of(false).count(), List::of(true).count()], [36, 612]);
    assert!(Number::listed(List::Driver, 613).is_none() && Number::listed(List::Driver, 0).is_none());
    let numbered = |value| Number::listed(List::Driver, value).unwrap();
    let plain = numbered(39).format();
    assert_eq!((plain.kind, plain.buffers, plain.depth, plain.stencil_bits(), plain.accum().0), (Kind::Rgba, Buffers::Double, Depth::Unorm24, 0, 0));
    let full = numbered(28).format();
    assert_eq!((full.kind, full.depth, full.stencil_bits(), full.accum().0), (Kind::Rgb, Depth::Unorm24, 8, 64));
    assert_eq!(numbered(15).format().depth, Depth::Unorm16);
    assert_eq!([39, 75, 145, 577].map(|value| numbered(value).drawable()), [true, false, false, true]);
    assert_eq!(numbered(577).descriptor(), Number::new(1).unwrap().descriptor());
}

#[test]
fn the_driver_chooses_as_measured() {
    let wanted = Wanted { flags: 0x25, pixel_type: 0, color: 32, alpha: 0, accum: 0, depth: 0, stencil: 0 };
    let chosen = |wanted: Wanted| wanted.chosen_from(List::Driver).get();
    assert_eq!([chosen(wanted), chosen(Wanted { color: 24, ..wanted }), chosen(Wanted { depth: 16, ..wanted })], [39, 3, 51]);
    assert_eq!([chosen(Wanted { stencil: 8, accum: 64, ..wanted }), chosen(Wanted { flags: 0x24, color: 64, ..wanted })], [64, 73]);
    assert_eq!(chosen(Wanted { pixel_type: 1, color: 8, ..wanted }), 588);
}

proptest::proptest! {
    #[test]
    fn driver_numbers_stay_in_the_list(value in proptest::prelude::any::<u32>(), flags in proptest::prelude::any::<u32>(), color in proptest::prelude::any::<u8>()) {
        proptest::prop_assert_eq!(Number::listed(List::Driver, value).is_some(), (1..=List::Driver.count()).contains(&value));
        let wanted = Wanted { flags, pixel_type: 0, color, alpha: 0, accum: 0, depth: 0, stencil: 0 };
        let number = wanted.chosen_from(List::Driver);
        proptest::prop_assert_eq!(Number::listed(List::Driver, number.get()), Some(number));
        proptest::prop_assert!(number.format().stencil_bits() == 0 || number.get() > 576);
        proptest::prop_assert!(Number::drawable(number) || (145..577).contains(&number.get()) || number.get().wrapping_sub(1) % 144 >= 72);
        proptest::prop_assert_eq!(Number::descriptor(number)[0], 40);
    }
}
