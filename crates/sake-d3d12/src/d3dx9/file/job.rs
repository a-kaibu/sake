//! 方法を呼んで戻りを待つ間の続き。

use super::*;

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// Ex の装置かを聞く QueryInterface。
    #[save(1)]
    Pool,
    /// 見つかった IDirect3DDevice9Ex の Release。
    #[save(2)]
    PoolReleased,
    /// 写しの CreateTexture。
    #[save(3)]
    Staged,
    /// 画像から書く段の GetSurfaceLevel。
    #[save(4)]
    Surface,
    /// その GetDesc。
    #[save(5)]
    Described,
    /// その LockRect。
    #[save(6)]
    Locked,
    /// その AddRef。
    #[save(7)]
    Held,
    /// その UnlockRect。
    #[save(8)]
    Unlocked,
    /// その AddRef を返す Release。
    #[save(9)]
    Released,
    /// GetSurfaceLevel を返す Release。
    #[save(10)]
    Dropped,
    /// GetType。
    #[save(11)]
    Kind,
    /// GetLevelCount。
    #[save(12)]
    Count,
    /// 上の段を作る元の GetSurfaceLevel(0)。
    #[save(13)]
    Base,
    /// 下の段の GetSurfaceLevel。
    #[save(14)]
    Lower,
    /// 下の段の GetDesc。
    #[save(15)]
    LowerDescribed,
    /// 上の段の一度目の GetDesc。
    #[save(16)]
    UpperDescribed,
    /// 上の段の二度目の GetDesc。
    #[save(17)]
    UpperAgain,
    /// 上の段の LockRect。
    #[save(18)]
    UpperLocked,
    /// 上の段の AddRef。
    #[save(19)]
    UpperHeld,
    /// 下の段の二度目の GetDesc。
    #[save(20)]
    LowerAgain,
    /// 下の段の LockRect。
    #[save(21)]
    LowerLocked,
    /// 下の段の AddRef。
    #[save(22)]
    LowerHeld,
    /// 下の段の UnlockRect。
    #[save(23)]
    LowerUnlocked,
    /// 下の段の AddRef を返す Release。
    #[save(24)]
    LowerReleased,
    /// 上の段の UnlockRect。
    #[save(25)]
    UpperUnlocked,
    /// 上の段の AddRef を返す Release。
    #[save(26)]
    UpperReleased,
    /// 上の段の GetSurfaceLevel を返す Release。
    #[save(27)]
    UpperDropped,
    /// 最後の段の Release。
    #[save(28)]
    LastDropped,
    /// UpdateTexture。
    #[save(29)]
    Updated,
    /// 写しの Release。
    #[save(30)]
    StagingReleased,
    /// 失敗したときの、テクスチャの Release。
    #[save(31)]
    Abandoned,
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    #[save(1)]
    pub(super) ask: Ask,
    /// 作ったテクスチャ。
    #[save(2)]
    pub(super) made: Made,
    /// 書いている段の面。
    #[save(3)]
    pub(super) surface: Surface,
    /// 一つ上の段の面。
    #[save(4)]
    pub(super) upper: Surface,
    /// 書いている段。
    #[save(5)]
    pub(super) level: u32,
    /// 段の数。
    #[save(6)]
    pub(super) levels: u32,
    /// 頼みの答え。
    #[save(7)]
    pub(super) answer: u32,
    /// 待っている方法。
    #[save(8)]
    pub(super) step: Step,
    /// 書いている立方体の面。
    #[save(9, absent = 0)]
    pub(super) face: u32,
    /// ファイルから書いた最後の段。
    #[save(10, absent = 0)]
    pub(super) loaded: u32,
}
