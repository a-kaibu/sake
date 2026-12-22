//! 単精度の小数の引数の範囲。小数は 4 バイトの語のまま比べる: 正の数の語は値と同じ順に並ぶので、整数の比較で足りる
//! (単精度の比較と同じ答えになることを proofs の dwrite_float_ranges が全ての語で確かめる)。

/// 1.0。
pub(super) const ONE: u32 = 0x3F80_0000;
/// 256.0。
const LARGEST_GAMMA: u32 = 0x4380_0000;
/// 正の無限大。
const INFINITE: u32 = 0x7F80_0000;
/// 負の 0。
const NEGATIVE_ZERO: u32 = 0x8000_0000;

/// 0 より大きいか (無限大は受け、NaN は受けない)。
///
/// # 契約
/// - 後: 単精度の値として 0 より大きければ真 @kani(dwrite_float_ranges)
#[flux_rs::spec(fn(bits: u32) -> bool[bits >= 1 && bits <= 0x7F80_0000])]
pub(super) const fn positive(bits: u32) -> bool {
    bits >= 1 && bits <= INFINITE
}

/// 0 以上か (負の 0 と無限大は受け、NaN は受けない)。
///
/// # 契約
/// - 後: 単精度の値として 0 以上なら真 @kani(dwrite_float_ranges)
#[flux_rs::spec(fn(bits: u32) -> bool[bits <= 0x7F80_0000 || bits == 0x8000_0000])]
pub(super) const fn not_negative(bits: u32) -> bool {
    bits <= INFINITE || bits == NEGATIVE_ZERO
}

/// 0 より大きく 256 以下か。
///
/// # 契約
/// - 後: 単精度の値として 0 より大きく 256 以下なら真 @kani(dwrite_float_ranges)
#[flux_rs::spec(fn(bits: u32) -> bool[bits >= 1 && bits <= 0x4380_0000])]
pub(super) const fn gamma(bits: u32) -> bool {
    bits >= 1 && bits <= LARGEST_GAMMA
}

/// 0 以上 1 以下か (負の 0 は受ける)。
///
/// # 契約
/// - 後: 単精度の値として 0 以上 1 以下なら真 @kani(dwrite_float_ranges)
#[flux_rs::spec(fn(bits: u32) -> bool[bits <= 0x3F80_0000 || bits == 0x8000_0000])]
pub(super) const fn portion(bits: u32) -> bool {
    bits <= ONE || bits == NEGATIVE_ZERO
}

/// 数か (NaN でないか)。
///
/// # 契約
/// - 後: 単精度の値として NaN でなければ真 @kani(dwrite_float_ranges)
///
/// 篩型で絞らない: 符号のビットを除く演算は篩型に載らない (全ての語は proofs が確かめる)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn number(bits: u32) -> bool {
    bits & !NEGATIVE_ZERO <= INFINITE
}

/// 0 以上の値の 2 倍 (上へあふれれば無限大)。
///
/// # 契約
/// - 後: 単精度で 2 を掛けた値 @kani(dwrite_four_times)
///
/// 篩型で絞らない: 指数の桁の計算は篩型に載らない (全ての正の語は proofs が確かめる)
#[flux_rs::spec(fn(u32) -> u32)]
const fn twice(bits: u32) -> u32 {
    /// 指数を一つ増やす足し数 (2 倍)。
    const DOUBLE: u32 = 0x0080_0000;
    if bits < DOUBLE {
        // 非正規化数は仮数のまま 2 倍する (桁が上がれば最小の正規化数になる)。
        bits.wrapping_mul(2)
    } else if bits >= INFINITE - DOUBLE {
        INFINITE
    } else {
        bits.wrapping_add(DOUBLE)
    }
}

/// 正の値の 4 倍 (上へあふれれば無限大)。形式の既定のタブの幅。
///
/// # 契約
/// - 前: `bits` は [`positive`] @caller
/// - 後: 単精度で 4 を掛けた値 @kani(dwrite_four_times)
///
/// 篩型で絞らない: 指数の桁の計算は篩型に載らない (全ての正の語は proofs が確かめる)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn four_times(bits: u32) -> u32 {
    twice(twice(bits))
}
