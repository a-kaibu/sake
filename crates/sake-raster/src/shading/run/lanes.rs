//! 並びごとの演算。

use super::*;
use crate::shading::texture::wide;

/// 一つの要素ずつ `act` で求めた並び。
///
/// # 契約
/// - 後: どの番号も `act` の答え
pub(super) fn each<F: Fn(u32) -> u32>(a: &Lane, act: F) -> Lane {
    let mut made = *a;
    for made in &mut made {
        *made = act(*made);
    }
    made
}

/// 二つの並びから一つずつ `act` で求めた並び。
///
/// # 契約
/// - 後: どの番号も `act` の答え
pub(super) fn pair<F: Fn(u32, u32) -> u32>(a: &Lane, b: &Lane, act: F) -> Lane {
    let mut made = *a;
    for (made, b) in made.iter_mut().zip(b) {
        *made = act(*made, *b);
    }
    made
}

/// 単精度の二つの並びから一つずつ `act` で求めた並び。
///
/// # 契約
/// - 後: どの番号も `act` の答えの語。小さすぎる値は前も後も 0
pub(super) fn floats<F: Fn(f32, f32) -> f32>(a: &Lane, b: &Lane, act: F) -> Lane {
    pair(a, b, |a, b| math::flushed(act(math::real(a), math::real(b))))
}

/// 単精度の二つの並びを比べた真偽の並び。
///
/// # 契約
/// - 後: 真の番号は全てのビットが 1、偽は 0
pub(super) fn compared<F: Fn(f32, f32) -> bool>(a: &Lane, b: &Lane, act: F) -> Lane {
    pair(a, b, |a, b| truth(act(math::real(a), math::real(b))))
}

/// 真偽の語。
///
/// # 契約
/// - 後: 真は全てのビットが 1、偽は 0
pub(super) const fn truth(value: bool) -> u32 {
    if value { u32::MAX } else { 0 }
}

/// `mask` のビットが 1 の所を `new`、他を `old` にした並び。
///
/// # 契約
/// - 後: ビットごとの選び
pub(super) fn select(mask: &Lane, new: &Lane, old: &Lane) -> Lane {
    let mut made = *old;
    for ((made, new), mask) in made.iter_mut().zip(new).zip(mask) {
        *made = (*new & mask) | (*made & !mask);
    }
    made
}

/// 引数一つの命令 `op` の答え。
///
/// # 契約
/// - 後: 並びの一つずつの答え @test(sake::guests d3d11draw::the_default_host_matches_windows)
pub(super) fn unary(op: Unary, a: &Lane) -> Lane {
    let of = |act: fn(f32) -> f32| each(a, |a| math::flushed(act(math::real(a))));
    match op {
        Unary::Move => *a,
        Unary::Exp => of(math::exp2),
        Unary::Fraction => of(|a| a - a.floor()),
        Unary::ToInt => each(a, |a| math::int(f32::from_bits(a)).cast_unsigned()),
        Unary::ToUint => each(a, |a| math::uint(f32::from_bits(a))),
        Unary::FromInt => each(a, |a| math::from_int(a.cast_signed()).to_bits()),
        Unary::FromUint => each(a, |a| math::from_uint(a).to_bits()),
        Unary::Log => of(math::log2),
        Unary::Nearest => of(f32::round_ties_even),
        Unary::Floor => of(f32::floor),
        Unary::Ceil => of(f32::ceil),
        Unary::Trunc => of(f32::trunc),
        Unary::InverseRoot => of(|a| 1.0 / a.sqrt()),
        Unary::Root => of(f32::sqrt),
        Unary::Not => each(a, |a| !a),
        Unary::Negate => each(a, u32::wrapping_neg),
        Unary::Reciprocal => of(|a| 1.0 / a),
        Unary::ToHalf => each(a, |a| bits::to_half(math::flushed(math::real(a)))),
        Unary::FromHalf => each(a, |a| {
            let [low, high, ..] = a.to_le_bytes();
            wide::half(u16::from_le_bytes([low, high])).to_bits()
        }),
        Unary::CountBits => each(a, u32::count_ones),
        Unary::FirstHigh => each(a, bits::first_high),
        Unary::FirstLow => each(a, bits::first_low),
        Unary::FirstHighSigned => each(a, bits::first_high_signed),
        Unary::ReverseBits => each(a, u32::reverse_bits),
        Unary::SlopeAcross => slope(a, |lane| (lane % ACROSS) & !1, 1),
        Unary::SlopeDown => slope(a, |lane| (lane % ACROSS) & !1, ACROSS),
        Unary::SlopeAcrossFine => slope(a, |lane| lane & !1, 1),
        Unary::SlopeDownFine => slope(a, |lane| lane % ACROSS, ACROSS),
    }
}

/// 並びごとの、`origin` の並びから `step` 先の並びへの差。2×2 の組の四つの並びは、粗い差なら組の左上、細かい差なら同じ行か列の
/// 初めの並びを元にする。
///
/// # 契約
/// - 後: 元の並びと `step` 先の和 (元は符号を逆にする) @test(slopes_are_the_same_across_a_square)
fn slope(a: &Lane, origin: fn(usize) -> usize, step: usize) -> Lane {
    let at = |lane: usize| a.get(lane).copied().absent(Absent::PastEnd, 0);
    let from: Lane = core::array::from_fn(|lane| at(origin(lane)) ^ 0x8000_0000);
    let to: Lane = core::array::from_fn(|lane| at(origin(lane).saturating_add(step)));
    binary(Binary::Add, &to, &from)
}

/// 引数二つの命令 `op` の答え。
///
/// # 契約
/// - 後: 並びの一つずつの答え @test(sake::guests d3d11draw::the_default_host_matches_windows)
pub(super) fn binary(op: Binary, a: &Lane, b: &Lane) -> Lane {
    let signed = |act: fn(i32, i32) -> bool| pair(a, b, |a, b| truth(act(a.cast_signed(), b.cast_signed())));
    match op {
        Binary::Add => floats(a, b, |a, b| a + b),
        Binary::Mul => floats(a, b, |a, b| a * b),
        Binary::Div => floats(a, b, |a, b| a / b),
        Binary::Min => floats(a, b, f32::min),
        Binary::Max => floats(a, b, f32::max),
        Binary::Equal => compared(a, b, |a, b| a == b),
        Binary::Unequal => compared(a, b, |a, b| a != b),
        Binary::Less => compared(a, b, |a, b| a < b),
        Binary::AtLeast => compared(a, b, |a, b| a >= b),
        Binary::And => pair(a, b, |a, b| a & b),
        Binary::Or => pair(a, b, |a, b| a | b),
        Binary::Xor => pair(a, b, |a, b| a ^ b),
        Binary::AddInt => pair(a, b, u32::wrapping_add),
        Binary::SubtractInt => pair(a, b, u32::wrapping_sub),
        Binary::EqualInt => pair(a, b, |a, b| truth(a == b)),
        Binary::UnequalInt => pair(a, b, |a, b| truth(a != b)),
        Binary::LessInt => signed(|a, b| a < b),
        Binary::AtLeastInt => signed(|a, b| a >= b),
        Binary::MinInt => pair(a, b, |a, b| a.cast_signed().min(b.cast_signed()).cast_unsigned()),
        Binary::MaxInt => pair(a, b, |a, b| a.cast_signed().max(b.cast_signed()).cast_unsigned()),
        Binary::LessUint => pair(a, b, |a, b| truth(a < b)),
        Binary::MinUint => pair(a, b, u32::min),
        Binary::MaxUint => pair(a, b, u32::max),
        Binary::AtLeastUint => pair(a, b, |a, b| truth(a >= b)),
        Binary::Left => pair(a, b, u32::wrapping_shl),
        Binary::Right => pair(a, b, |a, b| a.cast_signed().wrapping_shr(b).cast_unsigned()),
        Binary::RightUint => pair(a, b, u32::wrapping_shr),
    }
}

/// 引数二つの命令の引数の値。整数の命令の符号の印は 2 の補数なので、`integer` で読む。
///
/// # 契約
/// - 後: 整数の命令なら `integer`、他は `plain` で読んだ二つ @test(a_shader_runs_every_lane)
#[inline]
pub(in crate::shading) fn operands<T, P: Fn(&Read) -> T, I: Fn(&Read) -> T>(op: Binary, [a, b]: [&Read; 2], plain: P, integer: I) -> [T; 2] {
    // 配列の map は wasm で展開されず、命令を回す所が値を写し続けるので、二つを書き下す。
    if op.integral() { [integer(a), integer(b)] } else { [plain(a), plain(b)] }
}

/// 符号の無い整数の積の上の 32 ビット。
///
/// # 契約
/// - 後: 64 ビットの積の上の半分 @test(integer_halves_match_wide_arithmetic)
pub(in crate::shading) fn unsigned_high(a: u32, b: u32) -> u32 {
    let [_, _, _, _, p, q, r, s] = u64::from(a).wrapping_mul(u64::from(b)).to_le_bytes();
    u32::from_le_bytes([p, q, r, s])
}

/// 符号のある整数の積の上の 32 ビット。
///
/// # 契約
/// - 後: 符号を保って広げた積の上の半分 @test(integer_halves_match_wide_arithmetic)
pub(in crate::shading) fn signed_high(a: u32, b: u32) -> u32 {
    let [_, _, _, _, p, q, r, s] = i64::from(a.cast_signed()).wrapping_mul(i64::from(b.cast_signed())).to_le_bytes();
    u32::from_le_bytes([p, q, r, s])
}

/// 初めの `width` 個の要素の内積。足す順は前の要素から。WGSL への書き直しも同じ順にする。
///
/// # 契約
/// - 後: `factors` の要素の積を `act` で順に足したもの @test(a_shader_runs_every_lane)
pub(in crate::shading) fn inner<T, F: Fn(usize) -> (T, T), G: Fn(Binary, &T, &T) -> T>(width: usize, factors: F, act: G) -> T {
    let product = |part| {
        let (a, b) = factors(part);
        act(Binary::Mul, &a, &b)
    };
    let mut sum = product(0);
    for part in 1..width {
        sum = act(Binary::Add, &sum, &product(part));
    }
    sum
}

/// 番号 `at` に、足し分 `more` を 32 ビットで足した番号。
///
/// # 契約
/// - 後: ホストの番地の幅に依らず同じ番号 @test(a_moved_index_wraps_at_32_bits)
pub(in crate::shading) fn moved_to(at: usize, more: u32) -> usize {
    host_len(word(at).wrapping_add(more))
}

/// 番号の下位の 32 ビット。
///
/// # 契約
/// - 後: ホストの番地の幅に依らず同じ値 @test(a_moved_index_wraps_at_32_bits)
pub(in crate::shading) fn word(at: usize) -> u32 {
    let [b0, b1, b2, b3, ..] = sake_num::len64(at).to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// 下から `width` ビットを `offset` の位置へ置いた印 (幅と位置は下の 5 ビット)。
///
/// # 契約
/// - 後: 位置から幅の分だけ 1 で、32 ビットを超える分は無い @test(a_field_mask_covers_its_bits)
pub(in crate::shading) const fn field_mask(width: u32, offset: u32) -> u32 {
    1_u32.wrapping_shl(width).wrapping_sub(1).wrapping_shl(offset)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn slopes_are_the_same_across_a_square(words in any::<Lane>()) {
            let [across, down] = [Unary::SlopeAcross, Unary::SlopeDown].map(|op| unary(op, &words));
            for at in 0..LANES {
                let origin = (at % ACROSS) & !1;
                for (made, step) in [(across, 1), (down, ACROSS)] {
                    let difference = binary(Binary::Add, &[words[origin.saturating_add(step)]; LANES], &[words[origin] ^ 0x8000_0000; LANES]);
                    prop_assert_eq!(made[at], difference[0]);
                }
            }
        }
    }
}
