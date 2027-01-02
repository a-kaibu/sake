//! UTF-8 の一文字の読み方。macOS の `iconv` が誤りを分ける順 (kikizake の mac/objc/iconvcomposing) に合わせる。

use sake_num::{Absent, OrAbsent as _};

use super::Fault;

/// 読んだ一文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    /// 文字の番号。
    pub code: u32,
    /// 使ったバイト数。
    pub length: usize,
}

/// `input` の先頭の一文字。
///
/// # 契約
/// - 後: 正しい UTF-8 は標準の読み方と同じ文字 @test(decoding_agrees_with_the_standard_library)
///
/// # Errors
/// 先頭のバイトが違うか途中で切れていれば [`Fault::Invalid`]、続きのバイトが違うか使えない番号なら [`Fault::Illegal`]。
/// 確かめていない形は [`Fault::Unmeasured`]。
pub fn first(input: &[u8]) -> Result<Read, Fault> {
    let lead = input.first().copied().ok_or(Fault::Invalid)?;
    let (length, least, bits) = match lead {
        0x00..=0x7F => return Ok(Read { code: u32::from(lead), length: 1 }),
        0xC0..=0xDF => (2, 0x80, lead & 0x1F),
        0xE0..=0xEF => (3, 0x800, lead & 0x0F),
        0xF0..=0xF4 => (4, 0x1_0000, lead & 0x07),
        0x80..=0xBF | 0xF8..=0xFF => return Err(Fault::Invalid),
        0xF5..=0xF7 => return Err(Fault::Unmeasured),
    };
    let follows = |byte: &u8| byte & 0xC0 == 0x80;
    let rest = input.get(1..length.min(input.len())).absent_default(Absent::PastEnd);
    if input.len() < length {
        // (切れていて、しかも続きでないバイトがある形は確かめていない)
        return Err(if rest.iter().all(follows) { Fault::Invalid } else { Fault::Unmeasured });
    }
    if !rest.iter().all(follows) {
        return Err(Fault::Illegal);
    }
    let code = rest.iter().fold(u32::from(bits), |code, byte| (code << 6) | u32::from(byte & 0x3F));
    let usable = code >= least && char::from_u32(code).is_some() && code != 0xFFFE && code != 0xFFFF;
    if usable { Ok(Read { code, length }) } else { Err(Fault::Illegal) }
}
