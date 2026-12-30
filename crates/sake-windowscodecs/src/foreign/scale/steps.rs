//! 縮尺を変える途中の状態。

pub use sake_windowscodecs_core::foreign::Scaled;
use super::*;

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 大きさの変換。
    pub(super) this: u32,
    /// 写す矩形の語。
    pub(super) words: [i32; 4],
    /// 呼んだ側の置き場。
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    pub(super) stride: u32,
    /// 源の行を読むブロック。
    pub(super) block: u32,
    /// 読んだ行の数。
    pub(super) done: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 源の行を読んだ。
    Read(Reading),
    /// 行を読む前に形式を聞いた。
    Line(Reading),
}
