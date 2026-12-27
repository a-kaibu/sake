//! RLE の圧縮の行。

use super::*;

/// 連長圧縮の読み手。
pub(super) struct Runs<'a> {
    pub(super) data: &'a [u8],
    pub(super) size: Size,
    pub(super) palette: &'a [u32],
    /// 読む位置。
    pub(super) at: usize,
    /// 左からの画素の数。
    pub(super) x: usize,
    /// 下からの行。
    pub(super) y: u32,
}
