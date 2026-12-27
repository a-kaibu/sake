//! 性質の試験の値の作り方と、f32 と f64 との変換。

use proptest::prelude::*;
use sake_cpu::alu::low32;
use sake_cpu::f80::Exceptions;
use sake_cpu::ieee::{self, Mode, Size};
use sake_cpu::inst::sse::{Float, Int, Lane};

pub(super) const WIDTHS: [Lane; 4] = [Lane::B, Lane::W, Lane::D, Lane::Q];

pub(super) const SIZES: [Size; 2] = [Size::Single, Size::Double];

pub(super) const INTS: [Int; 16] = [
    Int::Add, Int::Sub, Int::AddSigned, Int::SubSigned, Int::AddUnsigned, Int::SubUnsigned, Int::Equal, Int::Greater,
    Int::MulLow, Int::MulHigh, Int::MulHighUnsigned, Int::Average, Int::MinUnsigned, Int::MaxUnsigned, Int::MinSigned, Int::MaxSigned,
];

pub(super) const FLOATS: [Float; 6] = [Float::Add, Float::Sub, Float::Mul, Float::Div, Float::Min, Float::Max];

pub(super) fn one_of<T: Copy + core::fmt::Debug + 'static>(all: &'static [T]) -> impl Strategy<Value = T> {
    prop::sample::select(all)
}

/// 欄のバイトの数。
pub(super) const fn bytes(width: Lane) -> usize {
    match width {
        Lane::B => 1,
        Lane::W => 2,
        Lane::D => 4,
        Lane::Q => 8,
    }
}

/// 16 バイトを欄に切った、下からの値。
pub(super) fn cut(value: u128, width: Lane) -> Vec<u64> {
    value.to_le_bytes().chunks(bytes(width)).map(|lane| lane.iter().rev().fold(0, |all, byte| all << 8 | u64::from(*byte))).collect()
}

/// 端に寄せた 128 ビット。
pub(super) fn wide() -> impl Strategy<Value = u128> {
    prop_oneof![any::<u128>(), prop::array::uniform16(prop::sample::select(&[0u8, 1, 0x7F, 0x80, 0xFF][..])).prop_map(u128::from_le_bytes)]
}

/// 特別な値に寄せた、大きさ `size` の実数のビット。
pub(super) fn real(size: Size) -> BoxedStrategy<u64> {
    match size {
        Size::Single => prop_oneof![any::<u32>(), prop::sample::select(&[0u32, 0x8000_0000, 0x7F80_0000, 0xFF80_0000, 0x7FC0_0001, 0x7F80_0001, 1, 0x3F80_0000, 0xBF80_0000][..])].prop_map(u64::from).boxed(),
        Size::Double => prop_oneof![any::<u64>(), prop::sample::select(&[0u64, 1 << 63, 0x7FF0 << 48, 0xFFF0 << 48, 0x7FF8 << 48, 0x7FF0 << 48 | 1, 1, 0x3FF0 << 48, 0xBFF0 << 48][..])].boxed(),
    }
}

pub(super) fn sized() -> impl Strategy<Value = (Size, u64, u64)> {
    one_of(&SIZES).prop_flat_map(|size| (Just(size), real(size), real(size)))
}

/// ビットを倍精度の値にしたもの (単精度から広げても正確)。
pub(super) fn value(size: Size, bits: u64) -> f64 {
    match size {
        Size::Single => f64::from(f32::from_bits(low32(bits))),
        Size::Double => f64::from_bits(bits),
    }
}

/// 倍精度で計算した答えを大きさ `size` へ丸めたビット。二倍より二ビット多い精度なので、二度の丸めは一度と同じ。
pub(super) fn stored(size: Size, value: f64) -> u64 {
    match size {
        Size::Single => ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits,
        Size::Double => value.to_bits(),
    }
}

/// 合図を送る NaN か (仮数の一番上のビットが 0)。
pub(super) fn signals(size: Size, bits: u64) -> bool {
    let quiet = match size {
        Size::Single => 1 << 22,
        Size::Double => 1 << 51,
    };
    value(size, bits).is_nan() && bits & quiet == 0
}

pub(super) const fn exceptions(bits: u16) -> Exceptions {
    Exceptions::from_bits(bits & 0x3F)
}
