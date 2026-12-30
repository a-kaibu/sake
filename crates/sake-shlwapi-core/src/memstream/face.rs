//! 引数だけから決まる答え: 面の選び方と、いつも同じ答え。

use sake_num::guid;

/// E_NOTIMPL と E_NOINTERFACE。
pub(super) const E_NOTIMPL: u32 = 0x8000_4001;
pub(super) const E_NOINTERFACE: u32 = 0x8000_4002;
/// 流れが答える IID と、別のオブジェクトを返す IID (IMarshal・IAgileObject)。
const IID_IUNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
const IID_ISEQUENTIALSTREAM: [u8; 16] = guid(0x0C733A30_2A1C_11CE_ADE5_00AA0044773D);
const IID_ISTREAM: [u8; 16] = guid(0x0000000C_0000_0000_C000_000000000046);
const IID_IMARSHAL: [u8; 16] = guid(0x00000003_0000_0000_C000_000000000046);
const IID_IAGILEOBJECT: [u8; 16] = guid(0x94EA2B94_E9CC_49E0_C0FF_EE64CA8F5B90);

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
            Plain::Commit => 0,
            Plain::Revert | Plain::LockRegion | Plain::UnlockRegion => E_NOTIMPL,
        }
    }
}
