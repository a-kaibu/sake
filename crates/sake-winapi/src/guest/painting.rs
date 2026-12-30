//! 画素を描く関数の借りるメモリ。

use super::Memory;

/// 画素を描く関数の借りるメモリ。描いた画素の数をホストへ知らせる。
pub trait Painting: Memory {
    /// `pixels` 画素を描いた。
    fn drew(&mut self, pixels: u64);
}
