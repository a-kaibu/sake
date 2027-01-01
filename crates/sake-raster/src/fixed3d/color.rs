//! 色の値: 1 を全てとする単精度の赤・緑・青・アルファと、整数の桁との間の写し。

use crate::single::trunc_i32;

/// 赤・緑・青・アルファの四つ。
pub(super) type Rgba<T = f32> = [T; 4];

/// 8 ビットの値の割合。
///
/// # 契約
/// - 後: 255 で割った最も近い単精度の値 @kani(fixed3d_bytes_return)
pub(super) fn share(value: u8) -> f32 {
    f32::from(value) / 255.0
}

/// D3DCOLOR (上からアルファ・赤・緑・青) の四つのバイト。
///
/// # 契約
/// - 後: 赤・緑・青・アルファ @kani(fixed3d_bytes_return)
pub const fn bytes(color: u32) -> Rgba<u8> {
    let [blue, green, red, alpha] = color.to_le_bytes();
    [red, green, blue, alpha]
}

/// D3DCOLOR の四つの割合。
///
/// # 契約
/// - 後: [`bytes`] の一つずつの [`share`] @kani(fixed3d_bytes_return)
pub(super) fn color(color: u32) -> Rgba {
    bytes(color).map(share)
}

/// 0 から 1 で止めた値 `value`。
///
/// # 契約
/// - 後: 0 以上 1 以下で、間の値は変わらない。NaN は 0 @kani(fixed3d_bounds)
pub(super) const fn bounded(value: f32) -> f32 {
    if value > 0.0 { value.min(1.0) } else { 0.0 }
}

/// 割合 `value` の、`bits` 桁の整数 (D3D9.RT.UNORM)。
///
/// # 契約
/// - 前: `bits` は 16 以下 @caller
/// - 後: 0 から 1 で止めて一番大きい整数を掛け、最も近い整数 (半分は偶数) へ丸めた値。NaN は 0 @kani(fixed3d_bytes_return)
pub(super) fn quantized(value: f32, bits: u32) -> u32 {
    let most = 1u16.unbounded_shl(bits).wrapping_sub(1);
    trunc_i32((bounded(value) * f32::from(most)).round_ties_even()).unsigned_abs()
}

/// 割合 `value` の 8 ビットの整数。
///
/// # 契約
/// - 後: 8 桁の [`quantized`] @kani(fixed3d_bounds)
pub(super) fn byte(value: f32) -> u8 {
    // 2^23 を足すと小数部が最も近い整数 (半分は偶数) へ丸まり、仮数の下の 8 ビットが答えになる。
    let [low, ..] = (bounded(value) * 255.0 + 8_388_608.0).to_bits().to_le_bytes();
    low
}

/// 4 つの割合の 8 ビットの整数。配列の `map` は wasm で展開されず、画素ごとの呼び出しが残るので、並べて書く。
///
/// # 契約
/// - 後: 要素ごとの [`byte`] @kani(fixed3d_bounds)
pub(super) fn each_byte([first, second, third, fourth]: [f32; 4]) -> [u8; 4] {
    [byte(first), byte(second), byte(third), byte(fourth)]
}
