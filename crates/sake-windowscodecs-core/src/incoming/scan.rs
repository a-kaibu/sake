//! ゲームの流れの JPEG の画素を、写しに要る所まで読み足す呼び順。
//!
//! Windows は読んだ中身を持ち続け、写しの下の端の行が解読できなくなると、流れの今の位置から次の 4096 バイトを読む。解読した行より
//! 上を写すときは、先頭へ移って初めから読み直す (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。

use std::rc::Rc;

use crate::grid::lines;
use sake_image::{Consumed, Picture, Reached, Rect, Shrink};
use sake_save::Save;

use super::{Answer, Ask};

#[cfg(test)]
mod tests;

/// 一度に読む大きさ。
pub(super) const CHUNK: u32 = 4096;
/// 見出しの読みの失敗 (WINCODEC_ERR_BADHEADER)。
pub(super) const BAD_HEADER: u32 = 0x8898_2f61;
/// 画素の読みの失敗 (WINCODEC_ERR_BADIMAGE)。
const BAD_IMAGE: u32 = 0x8898_2f60;

/// 大きさ `size` の流れの一度の読みの大きさ。
///
/// # 契約
/// - 後: 4096 と流れの大きさの小さい方 @test(sake_windowscodecs_core::incoming::scan::tests::rows_are_read_as_they_are_needed)
///
/// 篩型で絞らない: 大きさはどの値でも
pub(super) fn chunk(size: u64) -> u32 {
    match u32::try_from(size) {
        Ok(size) => size.min(CHUNK),
        Err(core::num::TryFromIntError { .. }) => CHUNK,
    }
}

/// 写す行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// 一番上の行。
    pub top: u32,
    /// 下の端 (含まない)。
    pub bottom: u32,
}

impl Band {
    /// 矩形の占める行。
    ///
    /// # 契約
    /// - 後: 上の端と下の端は [`lines`] と同じ @test(a_band_covers_the_rows_of_its_rectangle)
    ///
    /// 篩型で絞らない: 矩形はどれでも
    #[must_use]
    pub const fn of(rect: Rect) -> Band {
        let rows = lines(rect);
        Band { top: rows.start, bottom: rows.end }
    }

    /// 行の数。
    ///
    /// # 契約
    /// - 後: 下の端が上の端より前なら 0 @test(a_band_covers_the_rows_of_its_rectangle)
    ///
    /// 篩型で絞らない: 端はどの値でも
    #[must_use]
    pub const fn height(self) -> u32 {
        self.bottom.saturating_sub(self.top)
    }
}

/// 次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulled {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 写す行が解読できる。
    Ready,
    /// 読みが失敗した。上から `ready` 行は解読できる。次の写しは初めから読む。
    Failed {
        /// 写しの答える HRESULT。
        result: u32,
        /// 解読できる行の数。
        ready: u32,
    },
    /// 読む順を測っていない。
    Unmeasured,
}

/// ゲームの流れの JPEG の読み具合。
#[derive(Clone, Debug, Save)]
pub struct Stream {
    /// 流れの先頭から読んだバイト。
    #[save(1)]
    bytes: Vec<u8>,
    /// 解読の進み。
    #[save(2)]
    consumed: Consumed,
    /// 上から写し終えた行の数。
    #[save(3)]
    rows: u32,
    /// 流れが終わりまで届いた。
    #[save(4)]
    ended: bool,
    /// 読みが失敗したので、次の写しは初めから読む。
    #[save(5)]
    lost: bool,
    /// 先頭へ移る呼び出しの答えを待っている。
    #[save(6)]
    moving: bool,
    /// 流れの大きさ。
    #[save(7)]
    size: u64,
    /// 写しの下の端。
    #[save(8)]
    bottom: u32,
    /// 解読している割合。違う割合の写しは、先頭へ移って初めから読む。
    #[save(9, absent = Shrink::Whole)]
    shrink: Shrink,
    /// 読んだ中身の絵と、作ったときの中身の長さ。
    #[save(skip = None)]
    pub picture: Option<(usize, Rc<Picture>)>,
}

impl Stream {
    /// デコーダーを作るまでに `bytes` を読んだ、大きさ `size` の流れ。
    ///
    /// # 契約
    /// - 後: まだ一行も写していない @test(sake_windowscodecs_core::incoming::scan::tests::rows_are_read_as_they_are_needed)
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも
    #[must_use]
    pub fn new(bytes: Vec<u8>, size: u64) -> Self {
        Self { bytes, consumed: Consumed::default(), rows: 0, ended: false, lost: false, moving: false, size, bottom: 0, shrink: Shrink::Whole, picture: None }
    }

    /// 読んだバイト。
    ///
    /// # 契約
    /// - 後: 流れの先頭からの中身 @test(sake_windowscodecs_core::incoming::scan::tests::rows_are_read_as_they_are_needed)
    ///
    /// 篩型で絞らない: 状態はどれでも
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// 次の写しは先頭へ移って初めから読む。形式の変換器が JPEG の絵を源にするとき、Windows は別の解読を初めから始める。
    ///
    /// # 契約
    /// - 後: 次の [`Stream::begin`] は先頭への移動から @test(sake_windowscodecs_core::incoming::scan::tests::going_back_reads_from_the_start)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    pub const fn rewind(&mut self) {
        self.lost = true;
    }

    /// 次の写しの解読の割合を `shrink` にする。Windows は割合ごとに解読をやり直すので、変えれば先頭から読む。
    ///
    /// # 契約
    /// - 後: 割合を変えた次の [`Stream::begin`] は先頭への移動から、同じ割合なら何も変えない @test(sake_windowscodecs_core::incoming::scan::tests::another_scale_reads_from_the_start)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列挙の値だけ
    pub fn scaled(&mut self, shrink: Shrink) {
        if self.shrink != shrink {
            self.shrink = shrink;
            self.lost = true;
            self.picture = None;
        }
    }

    /// `band` の写しを始める。
    ///
    /// # 契約
    /// - 後: 写し終えた行より上からの写しと失敗の後の写しは、先頭への移動から @test(sake_windowscodecs_core::incoming::scan::tests::going_back_reads_from_the_start)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 行はどの値でも
    pub fn begin(&mut self, band: Band) -> Pulled {
        self.bottom = band.bottom;
        if self.lost || band.top < self.rows {
            self.bytes.clear();
            self.picture = None;
            self.consumed = Consumed::default();
            (self.rows, self.ended, self.lost, self.moving) = (0, false, false, true);
            return Pulled::Ask(Ask::Go { at: 0 });
        }
        self.pump()
    }

    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 先頭への移動の失敗は `Unmeasured` @test(sake_windowscodecs_core::incoming::scan::tests::going_back_reads_from_the_start)
    /// - 後: 読みの失敗は、見出しが届く前と後で HRESULT が違う @test(sake_windowscodecs_core::incoming::scan::tests::a_failed_read_keeps_the_rows_above)
    /// - 後: 読み直した先頭が JPEG でなければ BADHEADER @test(sake_windowscodecs_core::incoming::scan::tests::a_restart_that_finds_no_jpeg_fails_the_copy)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
    pub fn step(&mut self, answer: &Answer) -> Pulled {
        let failed = answer.result & 0x8000_0000 != 0;
        if self.moving {
            self.moving = false;
            return if failed { Pulled::Unmeasured } else { self.pump() };
        }
        if failed {
            // 見出しの前の失敗は次の写しで初めから読む。後の失敗は流れの終わりと同じで、戻らない写しは読み足さない。
            if Consumed::headed(&self.bytes) == Reached::More {
                self.lost = true;
                return Pulled::Failed { result: BAD_HEADER, ready: 0 };
            }
            let ready = self.consumed.ready(&self.bytes, self.shrink);
            (self.ended, self.rows) = (true, ready);
            return Pulled::Failed { result: BAD_IMAGE, ready };
        }
        self.ended |= answer.bytes.is_empty();
        self.bytes.extend_from_slice(&answer.bytes);
        // 読み直した先頭が JPEG でなければ、見出しの読みの失敗と同じ (呼ばれた位置が先頭でない流れで測った)。
        if self.bytes.first_chunk::<2>().is_some_and(|mark| *mark != [0xff, 0xd8]) {
            self.lost = true;
            return Pulled::Failed { result: BAD_HEADER, ready: 0 };
        }
        self.pump()
    }

    /// 写しの行が解読できるか、次の読みを返す。
    ///
    /// # 契約
    /// - 後: 流れが終われば読み足さない @test(sake_windowscodecs_core::incoming::scan::tests::a_file_that_ends_early_is_read_once_more)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    fn pump(&mut self) -> Pulled {
        match self.consumed.advance(&self.bytes, self.ended, self.bottom, self.shrink) {
            Reached::Ready => {
                self.rows = self.bottom;
                Pulled::Ready
            }
            Reached::More => Pulled::Ask(Ask::Read { len: chunk(self.size) }),
            Reached::Unmeasured => Pulled::Unmeasured,
        }
    }
}
