//! 途中の呼び出しの状態。

pub use sake_windowscodecs_core::foreign::Turner;
use super::*;

/// 写しの途中の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 源。
    pub(super) source: u32,
    /// 読み方。
    pub(super) plan: Plan,
    /// 呼んだ側の置き場。
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    pub(super) stride: u32,
    /// 読みの置き場のブロック (直に読むなら 0)。
    pub(super) block: u32,
    /// 読んだ行の数。
    pub(super) done: u32,
}

/// 向きの変換が CopyPixels を受けて、源の大きさを待つ間に持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sizing {
    /// 向きの変換。
    pub(super) turner: Turner,
    /// 呼んだ側の矩形の語。
    pub(super) words: [i32; 4],
    /// 呼んだ側の置き場。
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    pub(super) stride: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 写しの前に大きさを聞いた。
    Sizing(Sizing),
    /// 源の行を読んだ。
    Read(Copying),
    /// 形式の変換器の初期化か写し。
    Convert(convert::Step),
    /// 源からビットマップを作る。
    Create(create::Step),
    /// 源の色からパレットを選ぶ。
    Sample(sample::Step),
    /// ゲストの作った源の上の大きさの変換。
    Scale(scale::Step),
    /// 源を毎回読むビットマップの据え付けが、源の写しを聞いた。
    View(view::Locking),
    /// 向きを変えた写しを持つ源の上の向きの変換。
    Direct(direct::Step),
}
