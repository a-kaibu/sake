//! ゲームの流れの JPEG の見出しを、Windows の読み手と同じ順と大きさで読む。
//!
//! 名乗りを調べた後、大きさと位置を聞き、走査の見出しが届くまで 4096 バイトずつ読む (docs/measured/windowscodecs.md の
//! 「ゲストの作った流れの JPEG」)。

use sake_image::{Consumed, Reached};

use super::scan::{BAD_HEADER, chunk};
use super::{Answer, Ask, Next, Opening, Stage};

#[cfg(test)]
mod tests;

/// 流れから読み終えた JPEG の見出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jpeg {
    /// 呼ばれたときの流れの位置。
    pub base: u64,
    /// Stat の答えた流れの大きさ。
    pub size: u64,
    /// 流れから読んだバイト。
    pub bytes: Vec<u8>,
}

impl Opening {
    /// JPEG の大きさを聞いた後の呼び出し。
    ///
    /// # 契約
    /// - 拒む: 最初の読みの失敗は BADHEADER で断る。続けての失敗と、見出しの前に終わる流れは `Unmeasured` @test(sake_windowscodecs_core::incoming::jpeg::tests::failures_follow_windows)
    /// - 後: 次の呼び出しか、読み終えた見出し @test(sake_windowscodecs_core::incoming::jpeg::tests::a_jpeg_is_read_in_the_order_of_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
    pub(super) fn jpeg(&mut self, answer: &Answer) -> Next {
        if answer.result & 0x8000_0000 != 0 {
            return self.jpeg_failed(answer.result);
        }
        match self.stage {
            Stage::JpegMeasured => {
                self.size = answer.value;
                self.ask(Stage::JpegPlaced, Ask::Here)
            }
            Stage::JpegPlaced => self.more(),
            Stage::JpegHeader => {
                if answer.bytes.is_empty() {
                    return Next::Unmeasured;
                }
                self.head.broken = false;
                self.head.bytes.extend_from_slice(&answer.bytes);
                match Consumed::headed(&self.head.bytes) {
                    Reached::Ready => Next::Jpeg(Jpeg { base: self.base, size: self.size, bytes: core::mem::take(&mut self.head.bytes) }),
                    Reached::More => self.more(),
                    Reached::Unmeasured => Next::Unmeasured,
                }
            }
            Stage::Base | Stage::Sniff | Stage::Probe(_) | Stage::Probed | Stage::Rewound | Stage::Placed | Stage::Measured | Stage::AtSignature | Stage::Signature
            | Stage::AtHeader | Stage::Header | Stage::AtData | Stage::Data | Stage::AtPalette { .. } | Stage::Palette(_) | Stage::Leaving(_)
            | Stage::AtRecheck | Stage::Recheck | Stage::First | Stage::Held | Stage::Second | Stage::Again | Stage::Releasing(_) | Stage::AtBitmap | Stage::BitmapFile
            | Stage::BitmapSize | Stage::BitmapHeader | Stage::BitmapMeasured | Stage::BitmapPalette(_) => Next::Unmeasured,
        }
    }

    /// JPEG の読み手の呼び出しが `result` で失敗した後の呼び出し。
    ///
    /// # 契約
    /// - 拒む: 読めた後に続けて失敗すると `Unmeasured` @test(sake_windowscodecs_core::incoming::jpeg::tests::failures_follow_windows)
    /// - 後: 位置の問い合わせの失敗は、覚えた始まりへ戻してから返す。見出しの一度の失敗は、同じ所をもう一度読む @test(sake_windowscodecs_core::incoming::jpeg::tests::failures_follow_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: HRESULT はどの値でも
    fn jpeg_failed(&mut self, result: u32) -> Next {
        if self.stage == Stage::JpegMeasured {
            return self.refuse(result);
        }
        if self.stage == Stage::JpegPlaced {
            return self.leave(result);
        }
        if self.stage == Stage::JpegHeader && self.head.bytes.is_empty() {
            return self.leave(BAD_HEADER);
        }
        if self.stage != Stage::JpegHeader || self.head.broken {
            return Next::Unmeasured;
        }
        self.head.broken = true;
        self.more()
    }

    /// 次の 4096 バイト (流れがそれより短ければ、流れの大きさ) を読む。
    ///
    /// # 契約
    /// - 後: 読みの呼び出し @test(sake_windowscodecs_core::incoming::jpeg::tests::a_jpeg_is_read_in_the_order_of_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    fn more(&mut self) -> Next {
        self.ask(Stage::JpegHeader, Ask::Read { len: chunk(self.size) })
    }
}
