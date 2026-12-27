//! 塊と拡張の読み取り。

use super::*;

/// 読む位置。
pub(super) struct GifBytes<'a> {
    pub(super) data: &'a [u8],
    pub(super) at: usize,
}

/// 拡張の塊。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Extension<'a> {
    /// 絵の扱い: 旗・待つ時間・透明な番目。
    Control([u8; 4]),
    /// ほかの拡張。
    Other {
        /// 種類。
        label: u8,
        /// 名乗りから終わりの印までの全て。
        raw: &'a [u8],
        /// 長さの付いた小さい塊の並び。終わりの印は除く。
        body: &'a [u8],
    },
}

/// ファイルに並ぶ区画。
#[derive(Clone, Debug)]
pub(crate) enum Section<'a> {
    /// 拡張。
    Extension(Extension<'a>),
    /// 絵。
    Shot(Shot<'a>),
}
