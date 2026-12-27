//! 縮尺を変える途中の状態。

use super::*;

/// ゲストの作った源の上の、初期化した大きさの変換。
#[derive(Debug, Save)]
pub struct Scaled {
    /// 源 (参照を一つ持つ)。
    pub(crate) source: u32,
    /// 計算。
    pub(super) scaler: Rc<Scaler>,
    /// 前の CopyPixels から残る源の行。
    pub(super) held: Held,
    /// 源が行の途中で断ったか。そのあと Windows の残す行は測れていないので、次の写しは止まる。
    pub(super) broken: bool,
    /// 行を読む、源の写しのインターフェイス (参照を一つ持つ)。源の CopyPixels を読むなら 0。
    pub(super) transform: u32,
}

/// 初期化の引数。
#[derive(Clone, Copy, Debug, Save)]
pub struct Start {
    /// 作る物。
    pub(super) this: u32,
    /// 源。
    pub(super) source: u32,
    /// 頼まれた大きさ。
    pub(super) target: Size,
    /// 頼まれた補間の語。
    pub(super) mode: u32,
    /// 源の写しのインターフェイス。源が答えなければ 0。0 でなければ、尋ねて受けた参照を初期化の終わりに返す。
    pub(super) transform: u32,
    /// 写しのインターフェイスを使う道なら、その答えた大きさ。この道は、写しのインターフェイスの参照をもう一つ持つ。
    pub(super) closest: Option<Size>,
    /// 源の参照を足したか。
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
    pub(super) start: Start,
    /// 源の形式。
    pub(super) format: Format,
}

/// 大きさを聞き終えたもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Measured {
    /// 形式まで。
    pub(super) known: Known,
    /// 源の大きさ。
    pub(super) size: Size,
    /// 源に渡したパレットの物 (渡していなければ 0)。
    pub(super) palette: u32,
}

/// 写しの途中で持つもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reading {
    /// 大きさの変換。
    pub(super) this: u32,
    /// 写す矩形の語。
    pub(super) words: [i32; 4],
    /// 呼んだ側の置き場。
    pub(super) out: u32,
    /// 呼んだ側の行の幅。
    pub(super) stride: u32,
    /// 源の行を読むブロック。
    pub(super) block: u32,
    /// 読んだ行の数。
    pub(super) done: u32,
}

/// 源を呼んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Step {
    /// [`IID_TRANSFORM`] を尋ねた。
    Transform(Start),
    /// 一度目の形式を聞いた。
    First(Start),
    /// [`IID_CONVERTING`] を尋ねた。
    Converting(Start),
    /// 二度目の形式を聞いた。
    Second(Start),
    /// 三度目の形式を聞いた。
    Third(Start),
    /// 一度目の大きさを聞いた。
    Size(Known),
    /// 形式をもう一度聞いた。
    Again(Measured),
    /// 大きさをもう一度聞いた。
    Resized(Measured),
    /// パレットを聞いた。
    Palette(Measured),
    /// [`IID_PLANAR`] を尋ねた。
    Planar(Measured),
    /// 源の行を読んだ。
    Read(Reading),
    /// [`IID_CONVERTING`] の後で源に参照を足した。
    Held(Start),
    /// 写しのインターフェイスを答えた源に参照を足した。
    Found(Start),
    /// 写しのインターフェイスに参照を足した。
    Attached(Start),
    /// GetClosestSize を聞いた。
    Closest(Start),
    /// 大きさの後で形式を聞いた。
    Fitted(Start),
    /// 写しのインターフェイスの道をやめて、源の参照を返した。
    Leaving(Start),
    /// 写しのインターフェイスの参照を返した。
    Left(Start),
    /// 行を読む前に形式を聞いた。
    Line(Reading),
    /// 写しのインターフェイスに任せる物にする前に、[`IID_PLANAR`] を尋ねた。
    Shrunk(Start),
}
