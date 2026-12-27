//! 途中の呼び出しの状態。

use super::*;

/// ゲストの作った源の上の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turner {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    pub(crate) source: u32,
    /// 向き。
    #[save(2)]
    pub(super) turn: Turn,
    /// 初期化のときに源の答えた形式。
    #[save(3)]
    pub(super) format: Format,
    /// 向きを変えた大きさ。
    #[save(4)]
    pub(super) size: Size,
}

/// 初期化の途中の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Start {
    /// 作る物。
    #[save(1)]
    pub(super) this: u32,
    /// 源。
    #[save(2)]
    pub(super) source: u32,
    /// 向き。
    #[save(3)]
    pub(super) turn: Turn,
    /// 向きの指定の語。
    #[save(4, absent = 0)]
    pub(super) options: u32,
    /// 源の向きを変えた写しのインターフェイス。無ければ 0。
    #[save(5, absent = 0)]
    pub(super) transform: u32,
}

/// 写しの途中の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 源。
    #[save(1)]
    pub(super) source: u32,
    /// 読み方。
    #[save(2)]
    pub(super) plan: Plan,
    /// 呼んだ側の置き場。
    #[save(3)]
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    #[save(4)]
    pub(super) stride: u32,
    /// 読みの置き場のブロック (直に読むなら 0)。
    #[save(5)]
    pub(super) block: u32,
    /// 読んだ行の数。
    #[save(6)]
    pub(super) done: u32,
}

/// 向きの変換が CopyPixels を受けて、源の大きさを待つ間に持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sizing {
    /// 向きの変換。
    #[save(1)]
    pub(super) turner: Turner,
    /// 呼んだ側の矩形の語。
    #[save(2)]
    pub(super) words: [i32; 4],
    /// 呼んだ側の置き場。
    #[save(3)]
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    #[save(4)]
    pub(super) stride: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// 切り抜きの初期化が、源の大きさを聞いた。
    #[save(1)]
    Clip {
        /// 切り抜き。
        #[save(1)]
        this: u32,
        /// 源。
        #[save(2)]
        source: u32,
        /// 頼まれた矩形の語。
        #[save(3)]
        words: [i32; 4],
    },
    /// 向きの変換の初期化が、[`IID_PLANAR`] を尋ねた。
    #[save(2)]
    Planar(#[save(1)] Start),
    /// [`IID_TRANSFORM`] を尋ねた。
    #[save(3)]
    Transform(#[save(1)] Start),
    /// 形式を聞いた。
    #[save(4)]
    Format(#[save(1)] Start),
    /// [`IID_BITMAP`] を尋ねた。
    #[save(5)]
    Bitmap(#[save(1)] Start, #[save(2)] Format),
    /// 大きさを聞いた。
    #[save(6)]
    Sized(#[save(1)] Start, #[save(2)] Format),
    /// 写しの前に大きさを聞いた。
    #[save(7)]
    Sizing(#[save(1)] Sizing),
    /// 源の行を読んだ。
    #[save(8)]
    Read(#[save(1)] Copying),
    /// 形式の変換器の初期化か写し。
    #[save(9)]
    Convert(#[save(1)] convert::Step),
    /// 源からビットマップを作る。
    #[save(10)]
    Create(#[save(1)] create::Step),
    /// 源の色からパレットを選ぶ。
    #[save(11)]
    Sample(#[save(1)] sample::Step),
    /// ゲストの作った源の上の大きさの変換。
    #[save(12)]
    Scale(#[save(1)] scale::Step),
    /// 源を毎回読むビットマップの据え付けが、源の写しを聞いた。
    #[save(13)]
    View(#[save(1)] view::Locking),
    /// 向きを変えた写しを持つ源の上の向きの変換。
    #[save(14)]
    Direct(#[save(1)] direct::Step),
}
