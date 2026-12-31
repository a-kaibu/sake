//! 周の前に計算した番地の置き場。

use sake_ssa::ir::Value;

/// 周で変わらない番地へのアクセスのために周の前に計算した三つ組。
pub(super) struct Hoisted {
    /// 番地の値。
    pub(super) addr: Value,
    /// アクセスのバイト数 (頁はバイト数ごとに違う)。
    pub(super) bytes: u32,
    /// 表の項目の番地の局所変数。
    pub(super) entry: u32,
    /// アクセスの最後のバイトの頁の局所変数。
    pub(super) page: u32,
    /// 領域の先頭に番地を足したものの局所変数。
    pub(super) region: u32,
}
