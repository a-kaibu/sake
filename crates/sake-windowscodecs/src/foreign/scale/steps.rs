//! 縮尺を変える途中の状態。

use super::*;

/// ゲストの作った源の上の、初期化した大きさの変換。
#[derive(Debug, Save)]
pub struct Scaled {
    /// 源 (参照を一つ持つ)。
    #[save(1)]
    pub(crate) source: u32,
    /// 計算。
    #[save(2)]
    pub(super) scaler: Rc<Scaler>,
    /// 前の CopyPixels から残る源の行。
    #[save(3)]
    pub(super) held: Held,
    /// 源が行の途中で断ったか。そのあと Windows の残す行は測れていないので、次の写しは止まる。
    #[save(4)]
    pub(super) broken: bool,
    /// 行を読む、源の写しのインターフェイス (参照を一つ持つ)。源の CopyPixels を読むなら 0。
    #[save(5, absent = 0)]
    pub(super) transform: u32,
}

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 作る物。
    #[save(1)]
    pub(super) this: u32,
    /// 源。
    #[save(2)]
    pub(super) source: u32,
    /// 頼まれた大きさ。
    #[save(3)]
    pub(super) target: Size,
    /// 頼まれた補間の語。
    #[save(4)]
    pub(super) mode: u32,
    /// 源の写しのインターフェイス。源が答えなければ 0。0 でなければ、尋ねて受けた参照を初期化の終わりに返す。
    #[save(5, absent = 0)]
    pub(super) transform: u32,
    /// 写しのインターフェイスを使う道なら、その答えた大きさ。この道は、写しのインターフェイスの参照をもう一つ持つ。
    #[save(6, absent = None)]
    pub(super) closest: Option<Size>,
    /// 源の参照を足したか (古い保存の続きは、足していないので終わりに足す)。
    #[save(7, absent = false)]
    pub(super) held: bool,
}

impl Start {
    /// 初期化を `code` で断る前に返す参照を、返す順に。
    ///
    /// # 契約
    /// - 後: 尋ねて受けた写しのインターフェイス、足した源、足した写しのインターフェイスの順 @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
    pub(super) fn taken(self) -> Vec<u32> {
        let asked = (self.transform != 0).then_some(self.transform);
        let source = self.held.then_some(self.source);
        let attached = self.closest.map(|_| self.transform);
        [asked, source, attached].into_iter().flatten().collect()
    }
}

/// 形式を聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Known {
    /// 引数。
    #[save(1)]
    pub(super) start: Start,
    /// 源の形式。
    #[save(2)]
    pub(super) format: Format,
}

/// 大きさを聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Measured {
    /// 形式まで。
    #[save(1)]
    pub(super) known: Known,
    /// 源の大きさ。
    #[save(2)]
    pub(super) size: Size,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    #[save(3)]
    pub(super) palette: u32,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 大きさの変換。
    #[save(1)]
    pub(super) this: u32,
    /// 写す矩形の語。
    #[save(2)]
    pub(super) words: [i32; 4],
    /// 呼んだ側の置き場。
    #[save(3)]
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    #[save(4)]
    pub(super) stride: u32,
    /// 源の行を読むブロック。
    #[save(5)]
    pub(super) block: u32,
    /// 読んだ行の数。
    #[save(6)]
    pub(super) done: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// [`IID_TRANSFORM`] を尋ねた。
    #[save(1)]
    Transform(#[save(1)] Start),
    /// 一度目の形式を聞いた。
    #[save(2)]
    First(#[save(1)] Start),
    /// [`IID_CONVERTING`] を尋ねた。
    #[save(3)]
    Converting(#[save(1)] Start),
    /// 二度目の形式を聞いた。
    #[save(4)]
    Second(#[save(1)] Start),
    /// 三度目の形式を聞いた。
    #[save(5)]
    Third(#[save(1)] Start),
    /// 一度目の大きさを聞いた。
    #[save(6)]
    Size(#[save(1)] Known),
    /// 形式をもう一度聞いた。
    #[save(7)]
    Again(#[save(1)] Measured),
    /// 大きさをもう一度聞いた。
    #[save(8)]
    Resized(#[save(1)] Measured),
    /// パレットを聞いた。
    #[save(9)]
    Palette(#[save(1)] Measured),
    /// [`IID_PLANAR`] を尋ねた。
    #[save(10)]
    Planar(#[save(1)] Measured),
    /// 源の行を読んだ。
    #[save(11)]
    Read(#[save(1)] Reading),
    /// [`IID_CONVERTING`] の後で源に参照を足した。
    #[save(12)]
    Held(#[save(1)] Start),
    /// 写しのインターフェイスを答えた源に参照を足した。
    #[save(13)]
    Found(#[save(1)] Start),
    /// 写しのインターフェイスに参照を足した。
    #[save(14)]
    Attached(#[save(1)] Start),
    /// GetClosestSize を聞いた。
    #[save(15)]
    Closest(#[save(1)] Start),
    /// 大きさの後で形式を聞いた。
    #[save(16)]
    Fitted(#[save(1)] Start),
    /// 写しのインターフェイスの道をやめて、源の参照を返した。
    #[save(17)]
    Leaving(#[save(1)] Start),
    /// 写しのインターフェイスの参照を返した。
    #[save(18)]
    Left(#[save(1)] Start),
    /// 行を読む前に形式を聞いた。
    #[save(19)]
    Line(#[save(1)] Reading),
    /// 写しのインターフェイスに任せる物にする前に、[`IID_PLANAR`] を尋ねた。
    #[save(20)]
    Shrunk(#[save(1)] Start),
}
