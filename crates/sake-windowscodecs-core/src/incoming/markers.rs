//! WICDecodeMetadataCacheOnLoad でゲームの流れの JPEG のデコーダーを作るときの、見出しを読んだ後の呼び順。
//!
//! Windows は先頭へ移って見出しを読み直し、APPn と COM の塊を読み越えるたびに位置を聞く。塊があれば、塊ごとの読み手が項目の
//! たびに位置を聞き、移り、読み、戻る (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。

use sake_save::Save;

use super::exif::{self, Plan};
use super::jpeg::Jpeg;
use super::photoshop;
use super::xmp;
use super::scan::chunk;
use super::{Answer, Ask};

mod header;
mod items;
mod listing;
mod segment;
#[cfg(test)]
mod tests;

use listing::{Listed, segments};
use segment::{Later, Piece, Probe, Segment, Stretch};

/// 読み直しの失敗 (WINCODEC_ERR_BADIMAGE)。
const BAD_IMAGE: u32 = 0x8898_2f60;
/// APP1 の印。
const APP1: u8 = 0xe1;
/// Exif の APP1 の中身の始まり。
const EXIF: &[u8] = b"Exif\0\0";
/// XMP の APP1 の中身の始まり。
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// 空の XMP の中身で、位置だけを聞く回数。
const EMPTY_ASKS: u32 = 11;
/// Photoshop でない APP13 と同じに読む、`Photoshop` の名乗りだけの中身。
const BARE: &[u8] = b"Photoshop ";
/// Photoshop の APP13 の中身の始まり。
const PHOTOSHOP: [&[u8]; 2] = [b"Photoshop 3.0\0", b"Photoshop 2.5\0"];
/// TIFF の中身の、塊の印からの位置。
const TIFF: u64 = 10;
/// COM の印。
const COMMENT: u8 = 0xfe;
/// APP0 の印。
const APP0: u8 = 0xe0;
/// ICC の色の情報の APP2 の中身の始まり。
const PROFILE: &[u8] = b"ICC_PROFILE\0";
/// APP2 の印。
const APP2: u8 = 0xe2;
/// APP13 の印。
const APP13: u8 = 0xed;
/// APP14 の印。Adobe の塊でもほかの中身でも、読み手の前に見出しをもう一度読ませる。
const APP14: u8 = 0xee;
/// 二つ目の項目で読む、塊の頭の大きさの上限。
const FIRST: u32 = 33;

/// 次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marked {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 読み終えた。
    Done,
    /// 始まりへ戻して参照を返し、この HRESULT で断る。
    Failed(u32),
    /// 読み順を測っていない。
    Unmeasured,
}

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Step {
    /// 先頭へ移った。
    #[save(1)]
    Rewound,
    /// 見出しを読んだ。
    #[save(2)]
    Read,
    /// 塊を読み越えた後で、もう一度先頭へ移った。
    #[save(11)]
    Reloading,
    /// 塊を読み越えて位置を聞いた。
    #[save(3)]
    Passed,
    /// 読み越えた塊の先の読みの `index` 番目を呼んだ。
    #[save(12)]
    Probing {
        /// 呼び出しの番。
        #[save(1)]
        index: u32,
    },
    /// 塊の読み手が位置を聞いた。
    #[save(4)]
    Opened,
    /// 項目の前に位置を聞いた。
    #[save(5)]
    Placed,
    /// 項目へ移った。
    #[save(6)]
    Moved,
    /// 項目を読んだ。
    #[save(7)]
    Taken,
    /// 項目の後で戻った。
    #[save(8)]
    Returned,
    /// 塊の読み手が終わりに戻った。
    #[save(9)]
    Left,
    /// 失敗の後の戻り。あと `left` 回戻ってから `result` で断る。
    #[save(10)]
    Abandoned {
        /// 断りの HRESULT。
        #[save(1)]
        result: u32,
        /// 残りの戻りの数。
        #[save(2)]
        left: u32,
    },
}

/// 見出しを読み直して、塊の読み手が項目を読む途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Markers {
    /// 読み終えていた見出しのバイト。
    #[save(1)]
    head: Vec<u8>,
    /// 呼ばれたときの流れの位置。
    #[save(2)]
    base: u64,
    /// 流れの大きさ。
    #[save(3)]
    size: u64,
    /// 読み手を持つ塊。
    #[save(4)]
    segments: Vec<Segment>,
    /// 走査の見出しの終わり。
    #[save(5)]
    end: u64,
    /// 読み直した大きさ。
    #[save(6)]
    loaded: u64,
    /// 読み越えたか、読んでいる塊の番目。
    #[save(7)]
    segment: u32,
    /// 読んでいる項目の番目。
    #[save(8)]
    piece: u32,
    /// 塊の読み手が覚えた位置。
    #[save(9)]
    saved: u64,
    /// 直前の呼び出し。
    #[save(10)]
    step: Step,
    /// 塊の読み手の前の読み直しが残っているか。
    #[save(11, absent = false)]
    reread: bool,
    /// 塊を読み手にするときに ICC の塊を一つにまとめるか。
    #[save(12, absent = false)]
    grouped: bool,
    /// 今の項目の、読んでいる範囲の番目。
    #[save(13, absent = 0)]
    part: u32,
}

impl Markers {
    /// 読み終えた見出し `found` の流れを、先頭から読み直し始める。読み順を測っていない並びは `None`。
    ///
    /// # 契約
    /// - 拒む: [`segments`] の拒むもの @test(sake_windowscodecs_core::incoming::markers::tests::other_segments_are_not_measured)
    /// - 後: 最初の呼び出しは先頭への移動 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    #[must_use]
    pub fn new(found: &Jpeg) -> Option<(Self, Ask)> {
        let Listed { segments, end, adobe, grouped } = segments(&found.bytes)?;
        let markers = Self {
            head: found.bytes.clone(),
            base: found.base,
            size: found.size,
            segments,
            end,
            loaded: 0,
            segment: 0,
            piece: 0,
            saved: 0,
            step: Step::Rewound,
            reread: adobe,
            grouped,
            part: 0,
        };
        Some((markers, Ask::Go { at: 0 }))
    }

    /// 読み直す前に読み終えていた見出し。
    ///
    /// # 契約
    /// - 後: [`Markers::new`] に渡したもの @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    #[must_use]
    pub fn found(self) -> Jpeg {
        Jpeg { base: self.base, size: self.size, bytes: self.head }
    }

    /// 塊の読み手を作った後か。作った後に断っても、Windows の次の名乗りの読みは長くなる。
    ///
    /// # 契約
    /// - 後: 読み手の呼び出しを待つか、読み手の後で戻っている間は真 @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    #[must_use]
    pub const fn made_readers(&self) -> bool {
        matches!(self.step, Step::Opened | Step::Placed | Step::Moved | Step::Taken | Step::Returned | Step::Left | Step::Abandoned { .. })
    }

    /// 断る前の、流れを戻す呼び出しの一つを終えた後。残りは `left`。
    ///
    /// # 契約
    /// - 後: 残りが無ければ `result` で断る。あれば次を戻す @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    const fn abandoned(&mut self, result: u32, left: u32) -> Marked {
        if left == 0 { Marked::Failed(result) } else { self.abandon(result, left) }
    }

    /// 次の呼び出しを出して、`step` で待つ。
    ///
    /// # 契約
    /// - 後: 流れの呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    const fn ask(&mut self, step: Step, ask: Ask) -> Marked {
        self.step = step;
        Marked::Ask(ask)
    }

    /// 覚えた位置へ戻る。あと `left` 回戻る。
    ///
    /// # 契約
    /// - 後: 戻りの呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    const fn abandon(&mut self, result: u32, left: u32) -> Marked {
        let step = Step::Abandoned { result, left: left.saturating_sub(1) };
        self.ask(step, Ask::Back { at: self.saved })
    }
}
