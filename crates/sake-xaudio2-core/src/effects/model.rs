//! 効果の列の入れ替えでやり取りする値: 面、呼び出し、結果、手順。

use std::num::NonZeroU32;
use sake_save::Save;

/// XAUDIO2_E_INVALID_CALL。
pub const INVALID_CALL: u32 = 0x8896_0001;

/// ゲストの COM の面の番地 (NULL ではない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Object(pub NonZeroU32);

/// 開いた効果。持っている参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opened {
    /// IXAPO。
    #[save(1)]
    pub xapo: Object,
    /// IXAPOParameters。持たない効果もある。
    #[save(2)]
    pub parameters: Option<Object>,
}

/// 問い合わせる面。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Face {
    /// IXAPO。
    #[save(1)]
    Effect,
    /// IXAPOParameters。
    #[save(2)]
    Parameters,
}

/// 効果の方法の一つの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Call {
    /// QueryInterface。
    #[save(1)]
    Query {
        /// 呼ぶ面。
        #[save(1)]
        on: Object,
        /// 問い合わせる面。
        #[save(2)]
        face: Face,
    },
    /// IXAPO::GetRegistrationProperties。
    #[save(2)]
    Properties {
        /// IXAPO。
        #[save(1)]
        on: Object,
    },
    /// Release。
    #[save(3)]
    Release {
        /// 手放す面。
        #[save(1)]
        on: Object,
    },
    /// IXAPO::LockForProcess。
    #[save(4)]
    Lock {
        /// IXAPO。
        #[save(1)]
        on: Object,
        /// 列の何番目の効果か (形式を決める)。
        #[save(2)]
        at: u32,
    },
    /// IXAPO::UnlockForProcess。
    #[save(5)]
    Unlock {
        /// IXAPO。
        #[save(1)]
        on: Object,
    },
    /// IXAPO::Reset。
    #[save(6)]
    Reset {
        /// IXAPO。
        #[save(1)]
        on: Object,
    },
}

/// 呼び出しの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// QueryInterface が成功して面を返した。
    Found(Object),
    /// QueryInterface が失敗した。
    Missing,
    /// 返り値 (GetRegistrationProperties と LockForProcess の HRESULT、他は使わない)。
    Status(u32),
}

/// Windows で順を測っていないことが起きた。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// GetRegistrationProperties が失敗した。
    Properties,
    /// 調べた時にはあった IXAPO が、開く時に無い。
    Vanished,
    /// 呼び出しに合わない結果。
    Answer,
}

/// 前の列を外すわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Leaving {
    /// 列の入れ替えか、ソース声か混ぜる声を壊す。
    #[save(1)]
    Replaced,
    /// 主の声を壊す: 外す前に、全ての効果の Reset を呼ぶ。
    #[save(2)]
    MasterDestroyed,
}

/// 終わった時の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// 声の列はこの効果になる。
    Built(Vec<Opened>),
    /// 断られた。前の列は残る。
    Refused,
    /// LockForProcess が失敗した。声に効果は残らない。
    Failed(u32),
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 呼んで、結果を [`Change::answer`] に渡す。
    Call(Call),
    /// 終わり。
    Done(Done),
}
