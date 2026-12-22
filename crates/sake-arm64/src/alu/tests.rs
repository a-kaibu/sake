use super::*;
use proptest::prelude::*;

const SIZES: [Size; 2] = [Size::W, Size::X];

#[test]
fn logic_flags_come_from_the_result() {
    assert_eq!(logic_flags(Size::W, 0xFFFF_FFFF_0000_0000), Nzcv { n: false, z: true, c: false, v: false });
    assert_eq!(logic_flags(Size::W, 0x8000_0000), Nzcv { n: true, z: false, c: false, v: false });
    assert_eq!(logic_flags(Size::X, 0x8000_0000), Nzcv::CLEAR);
}

#[test]
fn extensions_read_only_their_width() {
    let value = 0x8899_AABB_CCDD_EEFF;
    assert_eq!(extend(Extend::Uxtb, value, 0), 0xFF);
    assert_eq!(extend(Extend::Uxth, value, 1), 0xEEFF << 1);
    assert_eq!(extend(Extend::Uxtw, value, 2), 0xCCDD_EEFF << 2);
    assert_eq!(extend(Extend::Uxtx, value, 0), value);
    assert_eq!(extend(Extend::Sxtx, value, 4), value << 4);
    assert_eq!(extend(Extend::Sxtb, value, 0), u64::MAX);
    assert_eq!(extend(Extend::Sxth, value, 0), 0xFFFF_FFFF_FFFF_EEFF);
    assert_eq!(extend(Extend::Sxtw, value, 3), 0xFFFF_FFFF_CCDD_EEFF << 3);
}

/// 要素の長さごとに、回した 1 の並びを全て作り、即値の全ての組の値の集合がちょうどそれと等しいことを確かめる。
#[test]
fn every_logical_immediate_is_a_distinct_repeated_run() {
    use std::collections::BTreeSet;
    for size in SIZES {
        let mut wanted = BTreeSet::new();
        for length in [2u32, 4, 8, 16, 32, 64].into_iter().filter(|&length| length <= size.bits()) {
            for run in 1..length {
                for start in 0..length {
                    // 値のビット at は、要素の中で start から run 個のビットの中なら 1。
                    wanted.insert((0..size.bits()).filter(|at| (at % length + length - start) % length < run).fold(0u64, |value, at| value | 1 << at));
                }
            }
        }
        let mut seen = BTreeSet::new();
        for n in [false, true] {
            for (immr, imms) in (0..64).flat_map(|immr| (0..64).map(move |imms| (immr, imms))) {
                seen.extend(logical_immediate(size, n, immr, imms));
            }
        }
        assert_eq!(seen, wanted);
    }
    assert_eq!(logical_immediate(Size::X, false, 0, 0b11_1100), Some(0x5555_5555_5555_5555));
    assert_eq!(logical_immediate(Size::X, true, 8, 7), Some(0xFF00_0000_0000_0000));
    assert_eq!(logical_immediate(Size::W, true, 0, 0), None);
}

#[test]
fn field_moves_match_their_two_shapes() {
    for size in SIZES {
        let bits = size.bits();
        for (r, s) in (0..bits).flat_map(|r| (0..bits).map(move |s| (r, s))) {
            let mask = field_move(size, r, s);
            let value = size.cut(0x9E37_79B9_7F4A_7C15);
            let moved = shift(Shift::Ror, size, value, r) & mask.copied & mask.span;
            let wanted = if s >= r { (value >> r) & ones(s - r + 1) } else { size.cut((value & ones(s + 1)) << (bits - r)) };
            assert_eq!(moved, wanted, "{size:?} {r} {s}");
            assert_eq!(mask.span, if s >= r { ones(s - r + 1) } else { ones(bits - r + s + 1) });
        }
    }
}

#[test]
fn extraction_joins_two_registers() {
    assert_eq!(extract(Size::W, 0x1234_5678, 0x9ABC_DEF0, 8), 0x789A_BCDE);
    assert_eq!(extract(Size::X, 1, 0, 1), 1 << 63);
    assert_eq!(extract(Size::X, 1, 2, 0), 2);
}

#[test]
fn division_never_traps() {
    assert_eq!(divide(Size::W, true, 0x8000_0000, 0xFFFF_FFFF), 0x8000_0000);
    assert_eq!(divide(Size::X, true, 1 << 63, u64::MAX), 1 << 63);
    for (size, signed) in [(Size::W, false), (Size::W, true), (Size::X, false), (Size::X, true)] {
        assert_eq!(divide(size, signed, 7, 0), 0);
        assert_eq!(divide(size, signed, 7, 2), 3);
    }
    // W は上の 32 ビットだけが立った除数を 0 と読む。
    assert_eq!(divide(Size::W, false, 7, 1 << 32), 0);
    assert_eq!(divide(Size::W, true, 0xFFFF_FFF9, 2), 0xFFFF_FFFD);
}

#[test]
fn crc_matches_the_published_check_values() {
    // "123456789" の CRC の公表された検査値。
    let digits = b"123456789";
    for (poly, check) in [(CrcPoly::Ieee, 0xCBF4_3926), (CrcPoly::Castagnoli, 0xE306_9283)] {
        assert_eq!(!digits.iter().fold(u32::MAX, |crc, &byte| crc32(poly, MemSize::B1, crc, u64::from(byte))), check);
        let eight = u64::from_le_bytes(*b"12345678");
        assert_eq!(!crc32(poly, MemSize::B1, crc32(poly, MemSize::B8, u32::MAX, eight), u64::from(b'9')), check);
        let halves = crc32(poly, MemSize::B2, crc32(poly, MemSize::B2, crc32(poly, MemSize::B4, u32::MAX, eight), eight >> 32), eight >> 48);
        assert_eq!(!crc32(poly, MemSize::B1, halves, u64::from(b'9')), check);
    }
}

/// 幅の中のビットを、下から並べた列。
fn bits_of(size: Size, value: u64) -> Vec<bool> {
    (0..size.bits()).map(|at| value >> at & 1 != 0).collect()
}

/// [`bits_of`] の逆。
fn value_of(bits: impl IntoIterator<Item = bool>) -> u64 {
    bits.into_iter().enumerate().fold(0, |value, (at, bit)| value | u64::from(bit) << at)
}

/// `group` ビットの組ごとに、組の中のバイトを逆の順に並べる。
fn swap_groups(size: Size, value: u64, group: usize) -> u64 {
    value_of(bits_of(size, value).chunks(group).flat_map(|group| group.rchunks(8).flatten().copied().collect::<Vec<_>>()))
}

proptest! {
    #[test]
    fn high_products_match_wide_multiplication(a: u64, b: u64) {
        prop_assert_eq!(u128::from(multiply_high(false, a, b)), (u128::from(a) * u128::from(b)) >> 64);
        let signed = i128::from(a.cast_signed()) * i128::from(b.cast_signed());
        prop_assert_eq!(i128::from(multiply_high(true, a, b).cast_signed()), signed >> 64);
    }

    #[test]
    fn unary_operations_match_a_bit_by_bit_model(value: u64, short in 0u32..64, invert: bool, wide: bool) {
        let size = Size::from_sf(wide);
        // 上に 0 か 1 が続く値も作る。
        let value = if invert { !(value >> short) } else { value >> short };
        let bits = bits_of(size, value);
        prop_assert_eq!(unary(Unary::ReverseBits, size, value), value_of(bits.iter().rev().copied()));
        prop_assert_eq!(unary(Unary::ReverseBytesIn16, size, value), swap_groups(size, value, 16));
        prop_assert_eq!(unary(Unary::ReverseBytes, size, value), swap_groups(size, value, if wide { 64 } else { 32 }));
        if wide {
            prop_assert_eq!(unary(Unary::ReverseBytesIn32, size, value), swap_groups(size, value, 32));
        }
        let zeros = bits.iter().rev().take_while(|&&bit| !bit).count();
        prop_assert_eq!(unary(Unary::LeadingZeros, size, value), u64::try_from(zeros).unwrap());
        let top = *bits.last().unwrap();
        let signs = bits.iter().rev().skip(1).take_while(|&&bit| bit == top).count();
        prop_assert_eq!(unary(Unary::LeadingSigns, size, value), u64::try_from(signs).unwrap());
    }
}
