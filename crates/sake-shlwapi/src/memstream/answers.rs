//! 引数だけから決まる答え: 面の選び方と、いつも同じ答え。

use super::*;

/// QueryInterface の IID への答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    /// 同じポインタ。
    Same,
    /// 別のオブジェクト。
    Marshaled,
    /// 知らない。
    Unknown,
}

/// `iid` への答え方。
///
/// # 契約
/// - 後: IUnknown・ISequentialStream・IStream は `Same`、IMarshal・IAgileObject は `Marshaled`、他は `Unknown` @kani(mem_stream_faces) @test(sake::guests memstream::the_default_host_matches_windows)
pub(super) const fn face(iid: &[u8; 16]) -> Face {
    match *iid {
        IID_IUNKNOWN | IID_ISEQUENTIALSTREAM | IID_ISTREAM => Face::Same,
        IID_IMARSHAL | IID_IAGILEOBJECT => Face::Marshaled,
        _ => Face::Unknown,
    }
}

/// 引数を見ずに決まった答えを返す関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plain {
    /// 溜めた書き込みは無いので、いつも済んでいる。
    Commit,
    /// 取り消しは無い。
    Revert,
    /// 範囲の鍵は無い。
    LockRegion,
    /// 範囲の鍵は無い。
    UnlockRegion,
}

impl Plain {
    /// 流れの関数の答え。
    ///
    /// # 契約
    /// - 後: Commit だけが S_OK、他は E_NOTIMPL @kani(mem_stream_plain) @test(sake::guests memstream::the_default_host_matches_windows)
    pub(super) const fn answer(self) -> u32 {
        match self {
            Plain::Commit => S_OK,
            Plain::Revert | Plain::LockRegion | Plain::UnlockRegion => E_NOTIMPL,
        }
    }
}
