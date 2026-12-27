//! 列挙の引数を知っているかの判定。

#[cfg(test)]
mod tests;

use sake_vector::real::Real;

/// D2D1_FACTORY_TYPE の最後。
const LAST_TYPE: u32 = 1;
/// D2D1_DEBUG_LEVEL の最後。
const LAST_LEVEL: u32 = 3;
/// D2D1_FILL_MODE の最後。
const LAST_FILL: u32 = 1;
/// D2D1_SWEEP_DIRECTION と D2D1_ARC_SIZE の最後。
const LAST_ARC: u32 = 1;

/// 塗り方 `mode` (D2D1_FILL_MODE) を知っているか。
///
/// # 契約
/// - 後: 0 か 1 なら `true` @kani(d2d_fill_modes) @test(sake-d2d1-core arguments::tests) @test(sake::guests d2dfact::the_default_host_matches_windows)
#[must_use]
pub const fn known_fill(mode: u32) -> bool {
    mode <= LAST_FILL
}

/// 頼まれた工場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Factory {
    /// 種類 (D2D1_FACTORY_TYPE)。
    pub kind: u32,
    /// 度合い (D2D1_DEBUG_LEVEL)。
    pub level: u32,
}

/// 頼まれた工場を作れるか。
///
/// # 契約
/// - 後: 種類が 0 か 1 で、度合いが 0 から 3 なら `true` @kani(d2d_factory_arguments) @test(sake-d2d1-core arguments::tests) @test(sake::guests d2dfact::the_default_host_matches_windows)
#[must_use]
pub const fn known_factory(Factory { kind, level }: Factory) -> bool {
    kind <= LAST_TYPE && level <= LAST_LEVEL
}

/// D2D1CreateFactory の後の最後のエラーが ERROR_SUCCESS か (他は ERROR_FILE_NOT_FOUND)。`first` はプロセスで最初の失敗か。
///
/// # 契約
/// - 後: 知らない種類と、度合いが 0 の D2D1_FACTORY_TYPE_SINGLE_THREADED は `false`、他とプロセスで最初の失敗は `true` @kani(d2d_factory_arguments) @test(sake-d2d1-core arguments::tests) @test(sake::guests d2derriid::the_default_host_matches_windows) @test(sake::guests d2derrlevel::the_default_host_matches_windows)
#[must_use]
pub const fn succeeds_quietly(Factory { kind, level }: Factory, first: bool) -> bool {
    first || kind == LAST_TYPE || (kind < LAST_TYPE && level != 0)
}

/// 弧の記述 (D2D1_ARC_SEGMENT の 7 語) を道が受けるか。
///
/// # 契約
/// - 後: 二つの半径が負でなく (-0 と NaN は負でない)、向きと大きさが 0 か 1 なら `true`。点と傾きは見ない @kani(d2d_arcs) @test(sake-d2d1-core arguments::tests) @test(sake::guests d2dfact::the_default_host_matches_windows)
#[must_use]
pub fn drawable(words: [u32; 7]) -> bool {
    let [_, _, width, height, _, sweep, size] = words;
    let negative = |radius: u32| Real::from_bits(radius).below(Real::ZERO);
    !negative(width) && !negative(height) && sweep <= LAST_ARC && size <= LAST_ARC
}
