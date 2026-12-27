//! 方法を呼んで戻りを待つ間の続き。

use super::*;

/// 呼んで戻りを待っている方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Step {
    /// Ex の装置かを聞く QueryInterface。
    Pool,
    /// 見つかった IDirect3DDevice9Ex の Release。
    PoolReleased,
    /// 写しの CreateTexture。
    Staged,
    /// 画像から書く段の GetSurfaceLevel。
    Surface,
    /// その GetDesc。
    Described,
    /// その LockRect。
    Locked,
    /// その AddRef。
    Held,
    /// その UnlockRect。
    Unlocked,
    /// その AddRef を返す Release。
    Released,
    /// GetSurfaceLevel を返す Release。
    Dropped,
    /// GetType。
    Kind,
    /// GetLevelCount。
    Count,
    /// 上の段を作る元の GetSurfaceLevel(0)。
    Base,
    /// 下の段の GetSurfaceLevel。
    Lower,
    /// 下の段の GetDesc。
    LowerDescribed,
    /// 上の段の一度目の GetDesc。
    UpperDescribed,
    /// 上の段の二度目の GetDesc。
    UpperAgain,
    /// 上の段の LockRect。
    UpperLocked,
    /// 上の段の AddRef。
    UpperHeld,
    /// 下の段の二度目の GetDesc。
    LowerAgain,
    /// 下の段の LockRect。
    LowerLocked,
    /// 下の段の AddRef。
    LowerHeld,
    /// 下の段の UnlockRect。
    LowerUnlocked,
    /// 下の段の AddRef を返す Release。
    LowerReleased,
    /// 上の段の UnlockRect。
    UpperUnlocked,
    /// 上の段の AddRef を返す Release。
    UpperReleased,
    /// 上の段の GetSurfaceLevel を返す Release。
    UpperDropped,
    /// 最後の段の Release。
    LastDropped,
    /// UpdateTexture。
    Updated,
    /// 写しの Release。
    StagingReleased,
    /// 失敗したときの、テクスチャの Release。
    Abandoned,
}

/// 方法を呼んで待つ間の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 呼び出し元の頼み。
    pub(super) ask: Ask,
    /// 作ったテクスチャ。
    pub(super) made: Made,
    /// 書いている段の面。
    pub(super) surface: Surface,
    /// 一つ上の段の面。
    pub(super) upper: Surface,
    /// 書いている段。
    pub(super) level: u32,
    /// 段の数。
    pub(super) levels: u32,
    /// 頼みの答え。
    pub(super) answer: u32,
    /// 待っている方法。
    pub(super) step: Step,
    /// 書いている立方体の面。
    pub(super) face: u32,
    /// ファイルから書いた最後の段。
    pub(super) loaded: u32,
}
