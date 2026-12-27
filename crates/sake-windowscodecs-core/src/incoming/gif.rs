//! ゲームの流れの GIF から WICDecodeMetadataCacheOnDemand のデコーダーを作るときの、読み手を調べた後の流れの呼び順。
//!
//! Windows の読み手は 4096 バイトの窓を通して最初の絵までの塊をたどる。塊ごとに、流れの位置を聞き、塊の始まりへ移り、元の位置へ
//! 戻る。規則は Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの GIF」)。

use sake_save::Save;

use super::Ask;

pub mod animation;
mod blocks;
mod bytes;
pub mod pixels;
#[cfg(test)]
mod tests;
mod walk;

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
const IMAGE: u8 = 0x2c;
/// 画面の見出しが短いときの答え (WINCODEC_ERR_STREAMREAD)。
const STREAM_READ: u32 = 0x8898_2f72;

/// 読み終えた最初の絵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Found {
    /// 画面の見出しと全体のパレット。
    #[save(1)]
    pub screen: Vec<u8>,
    /// 絵の前の図形の制御の中身。
    #[save(2)]
    pub control: Option<[u8; 4]>,
    /// 区切りを除いた絵の記述子。
    #[save(3)]
    pub descriptor: [u8; 9],
    /// 絵ごとのパレット。無ければ空。
    #[save(4)]
    pub local: Vec<u8>,
    /// LZW の符号の大きさ。
    #[save(5)]
    pub code: u8,
    /// 絵の区切りの位置。
    #[save(6)]
    pub at: u64,
    /// 読み手が持っている窓の先頭の位置。
    #[save(7)]
    pub from: u64,
    /// 読み手が持っている窓。
    #[save(8)]
    pub window: Vec<u8>,
}

impl Found {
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
    #[save(1)]
    pub from: u64,
    /// 窓。
    #[save(2)]
    pub window: Vec<u8>,
    /// 流れの位置。
    #[save(3)]
    pub position: u64,
    /// ここより前のバイトは使い終えた。
    #[save(4)]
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
    /// 最初の絵まで読んだ。
    Found(Found),
    /// 流れを返してこの HRESULT で断る。
    Failed(u32),
    /// 呼び順を測っていない形。
    Unmeasured,
}

/// 塊の中で、窓に要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Want {
    /// 塊の区切り。
    #[save(1)]
    Introducer,
    /// 拡張の種類。
    #[save(2)]
    Label,
    /// 小塊の長さ。
    #[save(3)]
    Length {
        /// 長さの位置。
        #[save(1)]
        at: u64,
        /// 拡張の種類。
        #[save(2)]
        label: u8,
    },
    /// アプリの拡張の一つ目の小塊の中身。
    #[save(4)]
    Name {
        /// 長さの位置。
        #[save(1)]
        at: u64,
    },
    /// 図形の制御の終わりの 0。
    #[save(5)]
    Terminator,
    /// 絵の記述子。
    #[save(6)]
    Descriptor,
    /// 絵の LZW の符号の大きさ。
    #[save(7)]
    CodeSize,
}

/// 位置を聞いて塊へ移って戻る間にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Inside {
    /// 何もしない。次は `next` の塊。
    #[save(1)]
    Skip {
        /// 次の塊の位置。
        #[save(1)]
        next: u64,
    },
    /// 文字の拡張の中身を流れから読む。次は `next` の塊。
    #[save(2)]
    Text {
        /// 次の塊の位置。
        #[save(1)]
        next: u64,
    },
    /// 図形の制御の中身を読む。
    #[save(3)]
    Control,
    /// 絵の記述子を読む。
    #[save(4)]
    Image,
}

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 先頭へ移った。
    #[save(1)]
    Start,
    /// 位置を聞いた。
    #[save(2)]
    Before,
    /// 初めの窓を読んだ。
    #[save(3)]
    Head,
    /// 窓の後で位置を聞いた。
    #[save(4)]
    After,
    /// 先頭へ戻した。
    #[save(5)]
    Zero,
    /// 大きさを聞いた。
    #[save(6)]
    Sized,
    /// 窓の終わりへ移った。
    #[save(7)]
    End,
    /// 画面の見出しを読む前に位置を聞いた。
    #[save(8)]
    Keep,
    /// 見出しのために先頭へ移った。
    #[save(9)]
    Top,
    /// 画面の見出しを読んだ。
    #[save(10)]
    Screen,
    /// 元の位置へ戻した。`failed` があれば断る。
    #[save(11)]
    Restore {
        /// 見出しの読みの失敗。
        #[save(1)]
        failed: Option<u32>,
    },
    /// 窓を読み直す位置へ移った。
    #[save(12)]
    Seek(#[save(1)] Want),
    /// 窓を読み直した。
    #[save(13)]
    Fill(#[save(1)] Want),
    /// 窓の残りに読み足した。
    #[save(14)]
    Gather(#[save(1)] Want),
    /// 塊の始まりへ行く前に位置を聞いた。
    #[save(15)]
    Here(#[save(1)] Inside),
    /// 塊の始まりへ移った。
    #[save(16)]
    Visit(#[save(1)] Inside),
    /// 文字の拡張の前に位置を聞いた。
    #[save(17)]
    TextPlace(#[save(1)] Inside),
    /// 文字の拡張を読んだ。
    #[save(18)]
    TextRead(#[save(1)] Inside),
    /// 文字の拡張の始まりへ戻した。
    #[save(19)]
    TextBack(#[save(1)] Inside),
    /// 元の位置へ戻した。
    #[save(20)]
    Return(#[save(1)] Inside),
    /// 図形の制御の前に位置を聞いた。
    #[save(21)]
    ControlPlace,
    /// 図形の制御の中身へ移った。
    #[save(22)]
    ControlSeek,
    /// 図形の制御の中身を読んだ。
    #[save(23)]
    ControlRead,
    /// 図形の制御の前の位置へ戻した。
    #[save(24)]
    ControlBack,
}

/// 流れをたどる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 直前の呼び出し。
    #[save(1)]
    stage: Stage,
    /// 流れの位置。
    #[save(2)]
    position: u64,
    /// 戻る位置。
    #[save(3)]
    saved: u64,
    /// 窓の先頭の位置。
    #[save(4)]
    from: u64,
    /// 窓。
    #[save(5)]
    window: Vec<u8>,
    /// 画面の見出しと全体のパレット。
    #[save(6)]
    screen: Vec<u8>,
    /// 今の塊の区切りの位置。
    #[save(7)]
    block: u64,
    /// 図形の制御の中身。
    #[save(8)]
    control: Option<[u8; 4]>,
    /// 絵の記述子。
    #[save(9)]
    descriptor: [u8; 9],
    /// 最初の絵より後をたどっている。
    #[save(10, absent = false)]
    skipping: bool,
}
