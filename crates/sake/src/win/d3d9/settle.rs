//! 装置とスワップチェーンの D3DPRESENT_PARAMETERS。

use super::bits::{A8R8G8B8, DepthFormat, X8R8G8B8};

/// D3DSWAPEFFECT_DISCARD。
const DISCARD: u32 = 1;
/// D3DSWAPEFFECT_FLIP。
pub(super) const FLIP: u32 = 2;
/// D3DSWAPEFFECT_COPY。
const COPY: u32 = 3;
/// 裏の面の最も多い数。
const MOST: u32 = 3;

/// D3DPRESENT_PARAMETERS の自動の深度の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AutoDepth {
    /// 作らない。形式の語は使われず、そのまま書き戻す。
    Absent {
        /// 形式の語。
        word: u32,
    },
    /// 作る。
    Made(DepthFormat),
}

impl AutoDepth {
    /// 自動の深度の面を作るかの語と形式の語から。
    ///
    /// # 契約
    /// - 拒む: 作るかの語が 0 か 1 でないか、作る形式を測っていなければ `None`
    /// - 後: [`AutoDepth::words`] の逆 @kani(d3d9_present_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(u32, u32) -> Option<Self>)]
    const fn from_words(enabled: u32, word: u32) -> Option<AutoDepth> {
        match (enabled, DepthFormat::from_word(word)) {
            (0, _) => Some(AutoDepth::Absent { word }),
            (1, Some(format @ (DepthFormat::D16 | DepthFormat::D24S8 | DepthFormat::D24X8))) => Some(AutoDepth::Made(format)),
            _ => None,
        }
    }

    /// 自動の深度の面を作るかの語と形式の語。
    ///
    /// # 契約
    /// - 後: [`AutoDepth::from_words`] の逆 @kani(d3d9_present_round_trip)
    #[flux_rs::spec(fn(Self) -> [u32; 2])]
    const fn words(self) -> [u32; 2] {
        match self {
            AutoDepth::Absent { word } => [0, word],
            AutoDepth::Made(format) => [1, format.word()],
        }
    }
}

/// 窓に描く、測った組の D3DPRESENT_PARAMETERS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Present {
    /// 裏の面の幅 (0 は窓に合わせる)。
    pub(super) width: u32,
    /// 裏の面の高さ (0 は窓に合わせる)。
    pub(super) height: u32,
    /// 裏の面の形式 (0 は表示の形式)。
    pub(super) format: u32,
    /// 裏の面の数 (0 は 1)。
    pub(super) count: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    pub(super) swap: u32,
    /// 描く窓。
    pub(super) window: u32,
    /// 自動の深度の面の形式。作らないときは語をそのまま覚える。
    pub(super) depth: AutoDepth,
    /// 旗 (D3DPRESENTFLAG_*)。
    flags: u32,
    /// 表への出しの間隔。
    pub(super) interval: u32,
}

impl Present {
    /// 十四語から。窓でない装置、標本を重ねる面、測っていない値なら `None`。
    ///
    /// # 契約
    /// - 拒む: 窓に描かない、標本の数か質が 0 でない、形式が 0・X8R8G8B8・A8R8G8B8 でない、表への出し方が、裏の面が三つまでの DISCARD か FLIP か、一つの COPY でない、深度の形式が D16・D24X8・D24S8 でない、更新の速さが 0 でなければ `None`
    /// - 後: 語の並びの順の欄 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_present_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (測っていない値は拒む)
    #[flux_rs::spec(fn([u32; 14]) -> Option<Self>)]
    pub(super) fn from_words(words: [u32; 14]) -> Option<Self> {
        let [width, height, format, count, samples, quality, swap, window, windowed, depth, depth_format, flags, refresh, interval] = words;
        let known = matches!(format, 0 | X8R8G8B8 | A8R8G8B8) && matches!((swap, count), (DISCARD | FLIP, 0..=3) | (COPY, 0 | 1)) && windowed == 1;
        let plain = (samples, quality, refresh) == (0, 0, 0);
        let depth = AutoDepth::from_words(depth, depth_format)?;
        (known && plain).then_some(Present { width, height, format, count, swap, window, depth, flags, interval })
    }

    /// D3DPRESENT_PARAMETERS の十四語。
    ///
    /// # 契約
    /// - 後: [`Present::from_words`] の逆 @kani(d3d9_present_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 14])]
    pub(super) const fn words(self) -> [u32; 14] {
        let [depth, depth_format] = self.depth.words();
        [self.width, self.height, self.format, self.count, 0, 0, self.swap, self.window, 1, depth, depth_format, self.flags, 0, self.interval]
    }

    /// 描く窓だけを替えた設定。
    ///
    /// # 契約
    /// - 後: 窓は `window` で、他の欄は変わらない @test(sake::guests d3d9chain::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Self, u32) -> Self)]
    pub(super) const fn onto(self, window: u32) -> Self {
        Present { window, ..self }
    }

    /// 0 の欄を決める。
    ///
    /// # 契約
    /// - 後: 幅と高さが 0 なら `client` の、形式が 0 なら `display`、数が 0 なら 1。他の欄は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, (u32, u32), u32) -> Self)]
    pub(super) fn settled(self, client: (u32, u32), display: u32) -> Self {
        let or = |given: u32, else_: u32| if given == 0 { else_ } else { given };
        Present { width: or(self.width, client.0), height: or(self.height, client.1), format: or(self.format, display), count: self.count.max(1), ..self }
    }
}

/// 足すスワップチェーンの設定の語 `words` を、実機が拒むか。
///
/// 実機 (guest/d3d9chain.golden): 全画面、0 の出し方、三つを超える裏の面、二つ以上の裏の面の COPY は D3DERR_INVALIDCALL。
///
/// # 契約
/// - 後: 上の四つのどれかなら真 @test(sake::guests d3d9chain::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (分けるだけ)
#[flux_rs::spec(fn(&[u32; 14]) -> bool)]
pub(super) const fn refused(words: &[u32; 14]) -> bool {
    let [_, _, _, count, _, _, swap, _, windowed, ..] = *words;
    windowed == 0 || swap == 0 || count > MOST || (swap == COPY && count > 1)
}
