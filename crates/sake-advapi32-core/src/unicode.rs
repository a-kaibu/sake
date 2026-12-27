//! `IsTextUnicode`: バイトの並びが UTF-16 の文章らしいかの判定 (Windows 実機 guest/istextunicode.golden・
//! istextunicodeja.golden・x64istextunicode.golden)。
//!
//! 長さの半分の文字を見る。最後の文字の上のバイトが 0 ならその文字を除き (1 文字だけで値が 0 の時は残す)、256 文字までにする。
//! 上下のバイトごとに、前の文字との差の絶対値を足した和を作り、下の和が上の和の重み倍より大きければ統計の印を付ける。重みは 3。
//! ANSI コードページが 932 で、呼び手が先頭のバイトの印を頼み、並びに先頭のバイトがあるときは、先頭のバイトの数が多いほど 2、1 と軽くする。
//! 見る文字が無ければ、頼まれた印によらず ASCII と制御文字の印を書いて偽を返す。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::{CodePage, is_lead};
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

const ASCII16: u32 = 0x0001;
const STATISTICS: u32 = 0x0002;
const CONTROLS: u32 = 0x0004;
const SIGNATURE: u32 = 0x0008;
const REVERSE_ASCII16: u32 = 0x0010;
const REVERSE_STATISTICS: u32 = 0x0020;
const REVERSE_CONTROLS: u32 = 0x0040;
const REVERSE_SIGNATURE: u32 = 0x0080;
const ILLEGAL_CHARS: u32 = 0x0100;
const ODD_LENGTH: u32 = 0x0200;
const DBCS_LEADBYTE: u32 = 0x0400;
const NULL_BYTES: u32 = 0x1000;

/// Unicode でないと言う印 (逆順と不正)。
const AGAINST: u32 = 0x0FF0;
/// Unicode だと言う印。
const FOR: u32 = 0xF00F;

/// 見る文字の数の上限。
const UNITS: u32 = 256;
/// 先頭のバイトを数えるバイトの数の上限。
const SCANNED: u32 = 512;

/// `IsTextUnicode` の借りる状態。
pub struct Reader<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 機械の ANSI コードページ。
    pub code_page: CodePage,
}

/// 長さ `size` バイトの並びから判定に使う文字。
///
/// # 契約
/// - 後: 2 バイトより短ければ何も読まずに空 @test(a_text_shorter_than_a_word_is_not_read)
/// - 後: 256 文字以下で、長さの半分以下 @test(only_the_first_words_are_examined)
fn words(guest: &mut Guest<'_>, buffer: Va, size: u32) -> Result<Vec<u16>, Halt> {
    let mut units = size >> 1;
    if units > 0 && size & 1 == 0 {
        let last = u16::from_le_bytes(guest.read(Va::new(buffer.get().wrapping_add(size.wrapping_sub(2))))?);
        if last >> 8 == 0 && !(units == 1 && last == 0) {
            units = units.saturating_sub(1);
        }
    }
    let mut words = Vec::new();
    for index in 0..units.min(UNITS) {
        words.push(u16::from_le_bytes(guest.read(Va::new(buffer.get().wrapping_add(index.wrapping_mul(2))))?));
    }
    Ok(words)
}

/// 初めの `size` バイト (512 バイトまで) の中の、932 の先頭のバイトを持つ文字の数。
fn leads(guest: &mut Guest<'_>, buffer: Va, size: u32) -> Result<u32, Halt> {
    let mut count: u32 = 0;
    let mut trail = false;
    for index in 0..size.min(SCANNED) {
        let [byte] = guest.read(Va::new(buffer.get().wrapping_add(index)))?;
        if trail {
            trail = false;
        } else if is_lead(byte) {
            count = count.saturating_add(1);
            trail = true;
        }
    }
    Ok(count)
}

/// 統計の重み。`size` は並びのバイト数、`leads` は先頭のバイトを持つ文字の数。
///
/// # 契約
/// - 後: 先頭のバイトが無ければ 3。多いほど重くならない @test(more_lead_bytes_never_weigh_more)
fn weight(size: u32, leads: u32) -> u32 {
    if leads == 0 {
        return 3;
    }
    // 4 バイトより短ければ引き算が回り、大きな数になる。
    let span = ((size >> 1).min(UNITS) >> 1).wrapping_sub(1);
    if leads < span / 3 {
        3
    } else if u64::from(leads) < u64::from(span).saturating_mul(2) / 3 {
        2
    } else {
        1
    }
}

/// 上下のバイトの差の和の大きさから決まる印。
fn statistics(words: &[u16], weight: u32) -> u32 {
    let (mut high, mut low): (u32, u32) = (0, 0);
    let mut before = [0_u8; 2];
    for word in words {
        let bytes = word.to_le_bytes();
        low = low.saturating_add(u32::from(bytes[0].abs_diff(before[0])));
        high = high.saturating_add(u32::from(bytes[1].abs_diff(before[1])));
        before = bytes;
    }
    let mut flags = 0;
    if high == 0 && low < 127 {
        flags |= ASCII16;
    } else if low == 0 {
        flags |= REVERSE_ASCII16;
    }
    if high.saturating_mul(weight) < low {
        flags |= STATISTICS;
    }
    if low.saturating_mul(weight) < high {
        flags |= REVERSE_STATISTICS;
    }
    flags
}

/// 文字の値から決まる印。
fn characters(words: &[u16]) -> u32 {
    let mut flags = 0;
    let mut before: u8 = 0;
    for (index, word) in words.iter().copied().enumerate() {
        match word {
            0x0009 | 0x000A | 0x000D | 0x0020 | 0x3000 => flags |= CONTROLS,
            0x0900 | 0x0A00 | 0x0D00 | 0x2000 => flags |= REVERSE_CONTROLS,
            0x0000 | 0x0A0D | 0xFFFE | 0xFFFF => flags |= ILLEGAL_CHARS,
            _ => {}
        }
        if index == 0 && word == 0xFEFF {
            flags |= SIGNATURE;
        }
        if index == 0 && word == 0xFFFE {
            flags |= REVERSE_SIGNATURE;
        }
        let [low, high] = word.to_le_bytes();
        // 改行の 2 バイトが文字の境をまたぐ。
        if index > 0 && matches!((before, low), (b'\r', b'\n') | (b'\n', b'\r')) {
            flags |= ILLEGAL_CHARS;
        }
        before = high;
    }
    // 末尾の Ctrl-Z と改行。
    if words.last().is_some_and(|&last| last == 0x0D0A || last >> 8 == 0x1A) {
        flags |= ILLEGAL_CHARS;
    }
    // 最後の文字の上のバイトを除く 0 のバイト。
    let last = words.len().saturating_sub(1);
    for (index, word) in words.iter().enumerate() {
        let [low, high] = word.to_le_bytes();
        if low == 0 || (high == 0 && index < last) {
            flags |= NULL_BYTES;
        }
    }
    flags
}

/// 見る文字があるときの答え。Unicode だと言う印があって、逆順と不正の印が無ければ真。
///
/// # 契約
/// - 後: 頼んだ印で答える @test(the_answer_follows_the_reported_flags)
const fn verdict(flags: u32) -> u32 {
    if flags & AGAINST == 0 && flags & FOR != 0 { 1 } else { 0 }
}

/// IsTextUnicode(lpv, iSize, lpiResult)。`lpiResult` があれば、そこの値で調べる印を絞り、付いた印を書き戻す。
/// 最後のエラーは変えない。
///
/// # 契約
/// - 後: 見る文字があれば、書き戻す印は呼び手の頼んだ印の中だけ @test(only_the_asked_tests_are_reported)
/// - 後: 頼んだ印で答える @test(the_answer_follows_the_reported_flags)
/// - 失敗: 何も変えない
///
/// # Errors
///
/// 並びを読めないか、`lpiResult` に書けなければ [`Halt::Fault`]。
pub fn is_text_unicode(state: Reader<'_>, (buffer, size, result): (Va, Number, Va)) -> Result<Answer, Halt> {
    let mut guest = state.guest;
    let size = size.0;
    let words = words(&mut guest, buffer, size)?;
    if words.is_empty() {
        if result.get() != 0 {
            guest.write(result, &(ASCII16 | CONTROLS).to_le_bytes())?;
        }
        return Ok(Answer::new(0));
    }
    // 書けない書き先は、先頭のバイトを数える前に止まる。
    let asked = if result.get() == 0 { None } else { Some(guest.modify(result, |asked| asked)?) };
    let japanese = matches!(state.code_page, CodePage::Japanese);
    let count = if japanese && asked.is_some_and(|asked| asked & DBCS_LEADBYTE != 0) { leads(&mut guest, buffer, size)? } else { 0 };
    let mut flags = characters(&words) | statistics(&words, weight(size, count));
    if size & 1 == 1 {
        flags |= ODD_LENGTH;
    }
    if count > 0 {
        flags |= DBCS_LEADBYTE;
    }
    if let Some(asked) = asked {
        flags &= asked;
        guest.write(result, &flags.to_le_bytes())?;
    }
    Ok(Answer::new(verdict(flags)))
}
