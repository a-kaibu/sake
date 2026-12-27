//! 塗る呼び出しの続き。

use super::*;

/// 呼び出しの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// テクスチャ。
    #[save(1)]
    pub(super) texture: u32,
    /// 画素ごとに呼ぶ関数。
    #[save(2)]
    pub(super) function: u32,
    /// 関数にそのまま渡す値。
    #[save(3)]
    pub(super) data: u32,
    /// 次に戻る所。
    #[save(4)]
    pub(super) step: Step,
    /// 段の数。
    #[save(5)]
    pub(super) levels: u32,
    /// 書いている段。
    #[save(6)]
    pub(super) level: u32,
    /// 関数が色を書く一行分の置き場 (0 はまだ取っていない)。
    #[save(7)]
    pub(super) colors: u32,
    /// 書いている面。
    #[save(8)]
    pub(super) surface: u32,
    /// 書いている面の形式と大きさとロックで分かったこと。
    #[save(9)]
    pub(super) target: Target,
    /// 次に関数を呼ぶ画素。
    #[save(10)]
    pub(super) at: Point<u32>,
}

/// ロックした面。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Target {
    /// D3DFORMAT。
    #[save(1)]
    pub(super) format: u32,
    /// 大きさ。
    #[save(2)]
    pub(super) size: Size<u32>,
    /// 一行目の番地。
    #[save(3)]
    pub(super) bits: u32,
    /// 行の間。
    #[save(4)]
    pub(super) pitch: u32,
}

/// 呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// GetLevelCount。
    #[save(1)]
    Counted,
    /// 段 0 の一度目の GetLevelDesc。
    #[save(2)]
    First,
    /// 段 0 の二度目の GetLevelDesc。
    #[save(3)]
    Second,
    /// 次の段の GetLevelDesc。
    #[save(4)]
    Described,
    /// GetSurfaceLevel。
    #[save(5)]
    Surfaced,
    /// 前の段の面の UnlockRect。
    #[save(6)]
    Unlocked {
        /// 次に書く面。
        #[save(1)]
        next: u32,
    },
    /// 前の段の面の Release。
    #[save(7)]
    Dropped {
        /// 次に書く面。
        #[save(1)]
        next: u32,
    },
    /// 面の GetDesc。
    #[save(8)]
    Desc,
    /// LockRect。
    #[save(9)]
    Locked,
    /// AddRef。
    #[save(10)]
    Held,
    /// ゲストの関数。
    #[save(11)]
    Called,
    /// 段の終わりの Release。
    #[save(12)]
    Filled,
    /// 最後の段の UnlockRect。
    #[save(13)]
    LastUnlocked,
    /// 最後の段の Release。
    #[save(14)]
    Done,
}

impl Job {
    /// 呼び出しの終わりに解くブロック。
    pub(in crate::d3dx9) const fn held(&self) -> Option<Va> {
        if self.colors == 0 { None } else { Some(Va::new(self.colors)) }
    }
}
