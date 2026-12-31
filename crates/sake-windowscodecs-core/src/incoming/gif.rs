//! ゲームの流れの GIF から WICDecodeMetadataCacheOnDemand のデコーダーを作るときの、読み手を調べた後の流れの呼び順。
//!
//! Windows の読み手は 4096 バイトの窓を通して最初の絵までの塊をたどる。塊ごとに、流れの位置を聞き、塊の始まりへ移り、元の位置へ
//! 戻る。規則は Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの GIF」)。

use sake_save::Save;

use super::Ask;

pub mod animation;
mod blocks;
mod bytes;
mod loading;
mod opened;
mod seen;
use seen::Seen;
pub mod pixels;
#[cfg(test)]
mod tests;
mod stage;
mod walk;

pub use loading::{Extent, Listed, Loaded};
use loading::Loading;
use stage::{Inside, Stage, Want};

/// 窓の大きさ。
const WINDOW: u32 = 4096;
/// 画面の見出しの長さ。
const SCREEN: u32 = 13;
/// 絵の記述子の、区切りを除いた長さ。
const DESCRIPTOR: u64 = 9;
/// 図形の制御の中身の長さ。
const CONTROL: u32 = 4;
/// 文字の拡張で、塊の始まりから読む長さ。
const TEXT: u32 = 19;
/// 実機で窓の切れ目にかかる形を測った、アプリの拡張の一つ目の小塊の長さ。
const APPLICATION: u8 = 11;
/// 絵の区切り。画素の小塊を飛ばすときの種類にも使う。
pub(crate) const IMAGE: u8 = 0x2c;
/// 画面の見出しが短いときの答え (WINCODEC_ERR_STREAMREAD)。
const STREAM_READ: u32 = 0x8898_2f72;

/// 読み終えた最初の絵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Found {
    /// 画面の見出しと全体のパレット。
    pub screen: Vec<u8>,
    /// 絵の前の図形の制御の中身。
    pub control: Option<[u8; 4]>,
    /// 区切りを除いた絵の記述子。
    pub descriptor: [u8; 9],
    /// 絵ごとのパレット。無ければ空。
    pub local: Vec<u8>,
    /// LZW の符号の大きさ。
    pub code: u8,
    /// 絵の区切りの位置。
    pub at: u64,
    /// 読み手が持っている窓の先頭の位置。
    pub from: u64,
    /// 読み手が持っている窓。
    pub window: Vec<u8>,
    /// 前の絵の後からこの絵の記述子までの塊。OnLoad では空。
    pub blocks: Box<[Listed]>,
}

impl Found {
    /// 画素の小塊が 1 つの窓に収まる大きさの絵か。1 画素の符号は 2 バイトを超えない。
    ///
    /// # 契約
    /// - 後: 画素の数の 2 倍が窓以下 @test(sake_windowscodecs_core::incoming::gif::animation::tests::a_failed_pixel_read_leaves_zeros)
    #[must_use]
    pub(super) fn fits(&self) -> bool {
        let [_, _, _, _, w0, w1, h0, h1, _] = self.descriptor;
        let pixels = u32::from(u16::from_le_bytes([w0, w1])).saturating_mul(u32::from(u16::from_le_bytes([h0, h1])));
        pixels.saturating_mul(2) <= WINDOW
    }

    /// 画素の小塊が始まる位置。
    ///
    /// # 契約
    /// - 後: 区切り、記述子、絵ごとのパレット、符号の大きさの次 @test(sake_windowscodecs_core::incoming::gif::tests::the_first_picture_is_reported)
    #[must_use]
    pub fn data(&self) -> u64 {
        let palette = match u64::try_from(self.local.len()) {
            Ok(len) => len,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        };
        self.at.saturating_add(11).saturating_add(palette)
    }
}

/// 読み手が持つ窓と、流れの位置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// 窓の先頭の位置。
    pub from: u64,
    /// 窓。
    pub window: Vec<u8>,
    /// 流れの位置。
    pub position: u64,
    /// ここより前のバイトは使い終えた。
    pub used: u64,
}

impl Held {
    /// 位置 `at` を、読み直さずに窓の続きから読めるか。
    ///
    /// # 契約
    /// - 後: 使い終えた所より後で、窓の中か窓の終わり @test(sake_windowscodecs_core::incoming::gif::animation::tests::the_order_matches_windows)
    #[must_use]
    pub fn reaches(&self, at: u64) -> bool {
        let end = self.from.saturating_add(bytes::wide(self.window.len()));
        self.used <= at && self.from <= at && at <= end
    }
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 絵の後で、ファイルの終わりの印を見た。
    Ended,
    /// 絵の後をたどる途中で、塊が流れの終わりで切れていた。
    Cut,
    /// 最初の絵まで読んだ。
    Found(Found),
    /// OnLoad の作成で、終わりまでたどった。
    Loaded(Box<Loaded>),
    /// 流れを返してこの HRESULT で断る。
    Failed(u32),
    /// 呼び順を測っていない形。
    Unmeasured,
}

/// 流れをたどる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 直前の呼び出し。
    stage: Stage,
    /// 流れの位置。
    position: u64,
    /// 戻る位置。
    saved: u64,
    /// 窓の先頭の位置。
    from: u64,
    /// 窓。
    window: Vec<u8>,
    /// 画面の見出しと全体のパレット。
    screen: Vec<u8>,
    /// 今の塊の区切りの位置。
    block: u64,
    /// 図形の制御の中身。
    control: Option<[u8; 4]>,
    /// 絵の記述子。
    descriptor: [u8; 9],
    /// 最初の絵より後をたどっている。
    skipping: bool,
    /// OnLoad の塊の中身の読み。OnDemand では `None`。
    loading: Option<Loading>,
    /// OnDemand で通り過ぎた、今の絵までの塊。
    seen: Seen,
}
