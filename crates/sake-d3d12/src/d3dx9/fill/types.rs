//! 塗る呼び出しの続き。

use super::*;

/// 呼び出しの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// テクスチャ。
    pub(super) texture: u32,
    /// 画素ごとに呼ぶ関数。
    pub(super) function: u32,
    /// 関数にそのまま渡す値。
    pub(super) data: u32,
    /// 次に戻る所。
    pub(super) step: Step,
    /// 段の数。
    pub(super) levels: u32,
    /// 書いている段。
    pub(super) level: u32,
    /// 関数が色を書く一行分の置き場 (0 はまだ取っていない)。
    pub(super) colors: u32,
    /// 書いている面。
    pub(super) surface: u32,
    /// 書いている面の形式と大きさとロックで分かったこと。
    pub(super) target: Target,
    /// 次に関数を呼ぶ画素。
    pub(super) at: Point<u32>,
}

/// ロックした面。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Target {
    /// D3DFORMAT。
    pub(super) format: u32,
    /// 大きさ。
    pub(super) size: Size<u32>,
    /// 一行目の番地。
    pub(super) bits: u32,
    /// 行の間。
    pub(super) pitch: u32,
}

/// 呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// GetLevelCount。
    Counted,
    /// 段 0 の一度目の GetLevelDesc。
    First,
    /// 段 0 の二度目の GetLevelDesc。
    Second,
    /// 次の段の GetLevelDesc。
    Described,
    /// GetSurfaceLevel。
    Surfaced,
    /// 前の段の面の UnlockRect。
    Unlocked {
        /// 次に書く面。
        next: u32,
    },
    /// 前の段の面の Release。
    Dropped {
        /// 次に書く面。
        next: u32,
    },
    /// 面の GetDesc。
    Desc,
    /// LockRect。
    Locked,
    /// AddRef。
    Held,
    /// ゲストの関数。
    Called,
    /// 段の終わりの Release。
    Filled,
    /// 最後の段の UnlockRect。
    LastUnlocked,
    /// 最後の段の Release。
    Done,
}

impl Job {
    /// 呼び出しの終わりに解くブロック。
    pub(in crate::d3dx9) const fn held(&self) -> Option<Va> {
        if self.colors == 0 { None } else { Some(Va::new(self.colors)) }
    }
}
