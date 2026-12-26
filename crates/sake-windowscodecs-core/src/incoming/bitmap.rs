//! ゲームの流れの BMP の見出しを、Windows の読み手と同じ順と大きさで読む。
//!
//! 流れの先頭から、ファイルの見出し、見出しの長さ、見出しの残りを続けて読み、大きさを聞いてから、パレットかビットの欄を読む。
//! 規則は Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの BMP」)。

use sake_save::Save;

use super::{Answer, Ask, Next, Opening, Stage, UNKNOWN_FORMAT};

#[cfg(test)]
mod tests;

/// 見出しの短い読みの答え (WINCODEC_ERR_STREAMREAD)。
const STREAM_READ: u32 = 0x8898_2f72;

/// ファイルの見出しの長さ。
const FILE_HEADER: u32 = 14;
/// 測った中で一番長い見出し (BITMAPV5HEADER)。
const LONGEST: u32 = 124;

/// 読んでいる BMP の見出し。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Head {
    /// 読んだ、ファイルの先頭からのバイト。
    #[save(1)]
    pub(super) bytes: Vec<u8>,
    /// ファイルの見出しの読みが失敗した。
    #[save(2)]
    pub(super) broken: bool,
}

/// 流れから読み終えた BMP の見出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// 呼ばれたときの流れの位置。
    pub base: u64,
    /// Stat の答えた流れの大きさ。
    pub size: u64,
    /// 画素より前の、ファイルの先頭からのバイト。
    pub bytes: Vec<u8>,
}

/// `at` からの 32 ビット。
///
/// # 契約
/// - 拒む: バイト列の外なら `None` @test(sake_windowscodecs_core::incoming::bitmap::tests::the_palette_size_follows_the_header)
/// - 後: 小さい桁からの値 @test(sake_windowscodecs_core::incoming::bitmap::tests::the_palette_size_follows_the_header)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// `at` からの 16 ビット。
///
/// # 契約
/// - 拒む: バイト列の外なら `None` @test(sake_windowscodecs_core::incoming::bitmap::tests::the_palette_size_follows_the_header)
/// - 後: 小さい桁からの値 @test(sake_windowscodecs_core::incoming::bitmap::tests::the_palette_size_follows_the_header)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
fn half(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// 大きさを聞いた後に読むバイト数 (パレットかビットの欄)。読み方を測っていない作りは `None`。
///
/// # 契約
/// - 拒む: 圧縮した絵、8 ビットより深い絵の色の数、画素との間に隙間のあるパレットと欄は `None` @test(sake_windowscodecs_core::incoming::bitmap::tests::the_palette_size_follows_the_header)
/// - 後: 色の数かビットの欄の大きさ @test(sake_windowscodecs_core::incoming::bitmap::tests::the_palette_size_follows_the_header)
///
/// 篩型で絞らない: 見出しはどのバイト列でも (拒む)
fn rest(bytes: &[u8]) -> Option<u32> {
    let pixels = word(bytes, 10)?;
    let len = word(bytes, 14)?;
    let core = len == 12;
    let bits = half(bytes, if core { 24 } else { 28 })?;
    let (compression, used) = if core { (0, 0) } else { (word(bytes, 30)?, word(bytes, 46)?) };
    let extra = match (compression, bits) {
        (0 | 3, 0) => return None,
        (0, 1..=8) => {
            let every = 1_u32.checked_shl(u32::from(bits))?;
            let count = if used == 0 || used > every { every } else { used };
            count.checked_mul(if core { 3 } else { 4 })?
        }
        (0, _) if used == 0 => 0,
        (3, 9..) if len == 40 => 12,
        (3, 9..) => 0,
        _ => return None,
    };
    if extra != 0 && FILE_HEADER.checked_add(len)?.checked_add(extra)? != pixels {
        return None;
    }
    Some(extra)
}

impl Opening {
    /// BMP の読み手の番の後、流れの先頭へ移った後の呼び出し。
    ///
    /// # 契約
    /// - 後: 次の呼び出し、読み終えた見出し、断りのどれか @test(sake_windowscodecs_core::incoming::bitmap::tests::a_bitmap_is_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::bitmap::tests::failures_and_short_reads_follow_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
    pub(super) fn bitmap(&mut self, answer: &Answer) -> Next {
        if answer.result & 0x8000_0000 != 0 {
            return self.bitmap_failed(answer.result);
        }
        match self.stage {
            Stage::AtBitmap => self.ask(Stage::BitmapFile, Ask::Read { len: FILE_HEADER }),
            Stage::BitmapFile => {
                if !self.taken(answer, FILE_HEADER) || !self.head.bytes.starts_with(b"BM") {
                    return Next::Unmeasured;
                }
                self.ask(Stage::BitmapSize, Ask::Read { len: 4 })
            }
            Stage::BitmapSize => {
                if self.head.broken {
                    return self.leave(UNKNOWN_FORMAT);
                }
                if !self.taken(answer, 4) {
                    return self.leave(STREAM_READ);
                }
                match word(&self.head.bytes, 14) {
                    Some(len) if len == 12 || (40..=LONGEST).contains(&len) => self.ask(Stage::BitmapHeader, Ask::Read { len: len.saturating_sub(4) }),
                    Some(_) | None => Next::Unmeasured,
                }
            }
            Stage::BitmapHeader => {
                let Some(len) = word(&self.head.bytes, 14) else { return Next::Unmeasured };
                if !self.taken(answer, len.saturating_sub(4)) {
                    return self.leave(STREAM_READ);
                }
                self.ask(Stage::BitmapMeasured, Ask::Stat)
            }
            Stage::BitmapMeasured => {
                self.size = answer.value;
                match rest(&self.head.bytes) {
                    Some(0) => self.bitmap_opened(),
                    Some(len) => self.ask(Stage::BitmapPalette(len), Ask::Read { len }),
                    None => Next::Unmeasured,
                }
            }
            Stage::BitmapPalette(len) => {
                if !self.taken(answer, len) {
                    return Next::Unmeasured;
                }
                self.bitmap_opened()
            }
            Stage::Base | Stage::Sniff | Stage::Probe(_) | Stage::Probed | Stage::Rewound | Stage::Placed | Stage::Measured | Stage::AtSignature | Stage::Signature
            | Stage::AtHeader | Stage::Header | Stage::AtData | Stage::Data | Stage::AtPalette { .. } | Stage::Palette(_) | Stage::Leaving(_)
            | Stage::AtRecheck | Stage::Recheck | Stage::First | Stage::Held | Stage::Second | Stage::Again | Stage::Releasing(_) | Stage::JpegMeasured | Stage::JpegPlaced | Stage::JpegHeader => Next::Unmeasured,
        }
    }

    /// BMP の読み手の呼び出しが `result` で失敗した後の呼び出し。
    ///
    /// # 契約
    /// - 後: ファイルの見出しが読めなくても、長さは読んでから断る。ほかはすぐに断る @test(sake_windowscodecs_core::incoming::bitmap::tests::failures_and_short_reads_follow_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: HRESULT はどの値でも
    fn bitmap_failed(&mut self, result: u32) -> Next {
        if self.stage == Stage::BitmapFile {
            self.head.broken = true;
            return self.ask(Stage::BitmapSize, Ask::Read { len: 4 });
        }
        let refused = self.stage == Stage::BitmapSize && self.head.broken;
        self.leave(if refused { UNKNOWN_FORMAT } else { result })
    }

    /// 読んだバイトを見出しに足して、`len` バイトに届いたか。
    ///
    /// # 契約
    /// - 後: 読めた分を足す @test(sake_windowscodecs_core::incoming::bitmap::tests::failures_and_short_reads_follow_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: バイト列はどれでも
    fn taken(&mut self, answer: &Answer, len: u32) -> bool {
        self.head.bytes.extend_from_slice(&answer.bytes);
        u32::try_from(answer.bytes.len()) == Ok(len)
    }

    /// 読み終えた見出し。
    ///
    /// # 契約
    /// - 後: 読んだバイトと流れの大きさ @test(sake_windowscodecs_core::incoming::bitmap::tests::a_bitmap_is_read_in_the_order_of_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 状態はどれでも
    fn bitmap_opened(&mut self) -> Next {
        Next::Bitmap(Bitmap { base: self.base, size: self.size, bytes: core::mem::take(&mut self.head.bytes) })
    }
}
