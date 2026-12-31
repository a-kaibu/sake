//! 正弦と余弦。
//!
//! CI の Windows の描画装置と同じ計算: 引数に 1/(2π) を掛けた小数の部分を一周とし、32 等分した点の正弦と余弦の表に、
//! 点からの残りの角の 3 次の正弦と 4 次の余弦を、加法定理で単精度のまま合わせる。

use sake_num::{Absent, OrAbsent as _, host_len};

use super::math;
use crate::single::trunc_i32;

/// 一周を 32 等分した角。
const STEP: u32 = 0x3E49_0FDB;

/// 1/(2π)。
const TURNS: u32 = 0x3E22_F983;

/// `k * STEP` の正弦。
const SINES: [u32; 32] = [
    0x0000_0000, 0x3E47_C5C2, 0x3EC3_EF16, 0x3F0E_39DA, 0x3F35_04F3, 0x3F54_DB32, 0x3F6C_835E, 0x3F7B_14BF,
    0x3F80_0000, 0x3F7B_14BE, 0x3F6C_835E, 0x3F54_DB30, 0x3F35_04F3, 0x3F0E_39D9, 0x3EC3_EF10, 0x3E47_C5C1,
    0xB3BB_BD2E, 0xBE47_C5CD, 0xBEC3_EF15, 0xBF0E_39DB, 0xBF35_04F5, 0xBF54_DB34, 0xBF6C_8361, 0xBF7B_14BE,
    0xBF80_0000, 0xBF7B_14BE, 0xBF6C_835D, 0xBF54_DB2F, 0xBF35_04EF, 0xBF0E_39DB, 0xBEC3_EF15, 0xBE47_C5BC,
];

/// `k * STEP` の余弦。
const COSINES: [u32; 32] = [
    0x3F80_0000, 0x3F7B_14BE, 0x3F6C_835E, 0x3F54_DB31, 0x3F35_04F3, 0x3F0E_39D9, 0x3EC3_EF15, 0x3E47_C5BC,
    0xB33B_BD2E, 0xBE47_C5C2, 0xBEC3_EF18, 0xBF0E_39DC, 0xBF35_04F3, 0xBF54_DB32, 0xBF6C_8360, 0xBF7B_14BF,
    0xBF80_0000, 0xBF7B_14BE, 0xBF6C_835E, 0xBF54_DB30, 0xBF35_04F1, 0xBF0E_39D6, 0xBEC3_EF0B, 0xBE47_C5C6,
    0x324C_DE2E, 0x3E47_C5C8, 0x3EC3_EF1B, 0x3F0E_39DD, 0x3F35_04F7, 0x3F54_DB31, 0x3F6C_835F, 0x3F7B_14BF,
];

/// 単精度の一回の計算の答え (小さすぎる値は 0)。
const fn kept(value: f32) -> f32 {
    f32::from_bits(math::flushed(value))
}

/// 語 `word` の角の、正弦と余弦の語。
///
/// # 契約
/// - 後: 無限はどちらも決まった NaN、NaN は黙った NaN、0 の正弦は引数のまま @test(angles_at_the_edges) @test(angles_match_the_measured_words)
pub(super) fn sine_cosine(word: u32) -> [u32; 2] {
    let value = math::real(word);
    if value.is_nan() {
        return [word | 0x0040_0000; 2];
    }
    if value.is_infinite() {
        return [0xFFC0_0000; 2];
    }
    let turns = kept(value * f32::from_bits(TURNS));
    let point = kept(turns - turns.floor()) * 32.0;
    let whole = point.floor();
    let rest = kept((point - whole) * f32::from_bits(STEP));
    let square = kept(rest * rest);
    let sine = kept(rest - kept(kept(square * rest) / 6.0));
    let cosine = kept(1.0 + kept(square * kept(-0.5 + kept(square * (1.0 / 24.0)))));
    let at = host_len(trunc_i32(whole).cast_unsigned() & 31);
    let [ahead, across] = [SINES, COSINES].map(|table| math::real(table.get(at).copied().absent(Absent::PastEnd, 0)));
    let made = kept(kept(ahead * cosine) + kept(across * sine));
    let other = kept(kept(across * cosine) - kept(ahead * sine));
    // 0 の正弦は、引数の符号を保つ。
    [if value == 0.0 { value.to_bits() } else { made.to_bits() }, other.to_bits()]
}
