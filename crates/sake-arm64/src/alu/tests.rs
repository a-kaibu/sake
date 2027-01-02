use sake_isa::Operands;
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
    use sake_ordered::BTreeSet;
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
                seen.extend(logical_immediate(size, n, Turned { immr, imms }));
            }
        }
        assert_eq!(seen, wanted);
    }
    assert_eq!(logical_immediate(Size::X, false, Turned { immr: 0, imms: 0b11_1100 }), Some(0x5555_5555_5555_5555));
    assert_eq!(logical_immediate(Size::X, true, Turned { immr: 8, imms: 7 }), Some(0xFF00_0000_0000_0000));
    assert_eq!(logical_immediate(Size::W, true, Turned { immr: 0, imms: 0 }), None);
}

#[test]
fn field_moves_match_their_two_shapes() {
    for size in SIZES {
        let bits = size.bits();
        for (r, s) in (0..bits).flat_map(|r| (0..bits).map(move |s| (r, s))) {
            let mask = field_move(size, Turned { immr: r, imms: s });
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
    assert_eq!(extract(Size::W, Joined { high: 0x1234_5678, low: 0x9ABC_DEF0 }, 8), 0x789A_BCDE);
    assert_eq!(extract(Size::X, Joined { high: 1, low: 0 }, 1), 1 << 63);
    assert_eq!(extract(Size::X, Joined { high: 1, low: 2 }, 0), 2);
}

#[test]
fn division_never_traps() {
    assert_eq!(divide(Size::W, Sign::Signed, Operands { a: 0x8000_0000, b: 0xFFFF_FFFF }), 0x8000_0000);
    assert_eq!(divide(Size::X, Sign::Signed, Operands { a: 1 << 63, b: u64::MAX }), 1 << 63);
    for (size, sign) in [(Size::W, Sign::Unsigned), (Size::W, Sign::Signed), (Size::X, Sign::Unsigned), (Size::X, Sign::Signed)] {
        assert_eq!(divide(size, sign, Operands { a: 7, b: 0 }), 0);
        assert_eq!(divide(size, sign, Operands { a: 7, b: 2 }), 3);
    }
    // W は上の 32 ビットだけが立った除数を 0 と読む。
    assert_eq!(divide(Size::W, Sign::Unsigned, Operands { a: 7, b: 1 << 32 }), 0);
    assert_eq!(divide(Size::W, Sign::Signed, Operands { a: 0xFFFF_FFF9, b: 2 }), 0xFFFF_FFFD);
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

/// `size` の幅のビット `at`。
const fn bit(value: u64, at: u32) -> u64 {
    value >> at & 1
}

/// 一つずつのビットの行き先 `to` から作る、並べ替えの答え。
fn permuted(size: Size, value: u64, to: impl Fn(u32) -> u32) -> u64 {
    (0..size.bits()).fold(0, |answer, at| answer | bit(value, at) << to(at))
}

/// `group` ビットの組の中でバイトを逆の順に並べる時の、ビット `at` の行き先。
const fn swapped(at: u32, group: u32) -> u32 {
    // 組の大きさは 2 の冪なので、組の中のバイトの番号を裏返すのは、位置の 8 以上の桁を裏返すこと。
    at ^ (group.wrapping_sub(1) & !7)
}

/// 一番上から下へ、ビットが `same` である間の数。
fn run_from(value: u64, top: u32, same: u64) -> u64 {
    let mut count: u32 = 0;
    for down in 0..=top {
        if bit(value, top.wrapping_sub(down)) != same {
            break;
        }
        count = down.wrapping_add(1);
    }
    u64::from(count)
}

proptest! {
    #[test]
    fn high_products_match_wide_multiplication(a: u64, b: u64) {
        prop_assert_eq!(u128::from(multiply_high(Sign::Unsigned, Operands { a, b })), u128::from(a).wrapping_mul(u128::from(b)) >> 64);
        let signed = i128::from(a.cast_signed()).wrapping_mul(i128::from(b.cast_signed()));
        prop_assert_eq!(i128::from(multiply_high(Sign::Signed, Operands { a, b }).cast_signed()), signed >> 64);
    }

    #[test]
    fn unary_operations_match_a_bit_by_bit_model(value: u64, short in 0u32..64, invert: bool, wide: bool) {
        let size = Size::from_sf(wide);
        // 上に 0 か 1 が続く値も作る。
        let value = if invert { !(value >> short) } else { value >> short };
        let top = size.bits().wrapping_sub(1);
        prop_assert_eq!(unary(Unary::ReverseBits, size, value), permuted(size, value, |at| top.wrapping_sub(at)));
        prop_assert_eq!(unary(Unary::ReverseBytesIn16, size, value), permuted(size, value, |at| swapped(at, 16)));
        prop_assert_eq!(unary(Unary::ReverseBytes, size, value), permuted(size, value, |at| swapped(at, size.bits())));
        if wide {
            prop_assert_eq!(unary(Unary::ReverseBytesIn32, size, value), permuted(size, value, |at| swapped(at, 32)));
        }
        prop_assert_eq!(unary(Unary::LeadingZeros, size, value), run_from(value, top, 0));
        prop_assert_eq!(unary(Unary::LeadingSigns, size, value), run_from(value, top, bit(value, top)).wrapping_sub(1));
    }

    /// 論理演算の旗は、幅の中の値の符号と 0 だけを言う。旗はレジスタの上の 4 ビットへ書いて戻せる。
    #[test]
    fn flags_say_sign_and_zero(value in prop_oneof![Just(0u64), Just(1 << 31), Just(1 << 32), Just(1 << 63), any::<u64>()], wide: bool, others: u64) {
        let size = Size::from_sf(wide);
        let flags = logic_flags(size, value);
        let (negative, zero) = if wide {
            (value.cast_signed() < 0, value == 0)
        } else {
            let [a, b, c, d, ..] = value.to_le_bytes();
            let low = i32::from_le_bytes([a, b, c, d]);
            (low < 0, low == 0)
        };
        prop_assert_eq!(flags, Nzcv { n: negative, z: zero, c: false, v: false });
        prop_assert_eq!(Nzcv::from_register(others).register(), others & 0xF000_0000);
        prop_assert_eq!(Nzcv::from_register(flags.register() | others & 0xFFFF_FFFF_0FFF_FFFF), flags);
    }

    /// 欄の移動は、欄を右へ写す (r が s 以下) か左へ写す。幅は下のビットだけを見る。
    #[test]
    fn a_field_move_carries_one_field(value: u64, immr in 0u32..64, imms in 0u32..64, wide: bool) {
        let size = Size::from_sf(wide);
        let last = size.bits().saturating_sub(1);
        let (r, s) = (immr & last, imms & last);
        let mask = field_move(size, Turned { immr, imms });
        let moved = shift(Shift::Ror, size, size.cut(value), r) & mask.copied & mask.span;
        for at in 0u32..64 {
            let from = if r <= s { at.checked_add(r).filter(|from| *from <= s) } else { at.checked_add(r).and_then(|from| from.checked_sub(size.bits())).filter(|from| *from <= s) };
            prop_assert_eq!(moved >> at & 1, from.filter(|_| at <= last).map_or(0, |from| value >> from & 1));
        }
    }

    /// 二つの値を並べて取り出した欄は、下の値の `lsb` から始まり、上の値へ続く。
    #[test]
    fn an_extract_joins_two_values(high: u64, low: u64, lsb in 0u32..64, wide: bool) {
        let size = Size::from_sf(wide);
        let bits = size.bits();
        let start = lsb & bits.saturating_sub(1);
        for at in 0..64 {
            let from = start.saturating_add(at);
            let wanted = if at >= bits { 0 } else if from < bits { low >> from & 1 } else { high >> from.saturating_sub(bits) & 1 };
            prop_assert_eq!(extract(size, Joined { high, low }, lsb) >> at & 1, wanted);
        }
    }
}

/// CRC-32 の、ビットを上から割る定義。値の下位のビットから順に入れ、反転した表し方の多項式は元の向きに戻して使う。
fn divided(poly: u32, crc: u32, value: u64, bytes: u32) -> u32 {
    let mut remainder = crc.reverse_bits();
    for at in 0..bytes.strict_mul(8) {
        let top = (remainder >> 31) ^ u32::from(value >> at & 1 == 1);
        remainder <<= 1;
        if top == 1 {
            remainder ^= poly;
        }
    }
    remainder.reverse_bits()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn crc32_is_the_remainder_of_the_reflected_division(crc in any::<u32>(), value in any::<u64>()) {
        for (poly, normal) in [(CrcPoly::Ieee, 0x04C1_1DB7), (CrcPoly::Castagnoli, 0x1EDC_6F41)] {
            for (width, bytes) in [(MemSize::B1, 1), (MemSize::B2, 2), (MemSize::B4, 4), (MemSize::B8, 8)] {
                prop_assert_eq!(crc32(poly, width, crc, value), divided(normal, crc, value, bytes));
            }
        }
    }
}
