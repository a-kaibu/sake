//! `InternetTimeToSystemTime` の日時の読み方。Cookie の `expires` も同じ読み方をする。
//!
//! 全て Windows 実機で測った (docs/measured/wininet.md)。
//! - 数の並びと英字の並びを順に 8 個まで語にする。他の文字は区切り。
//! - 英字の並びは頭の文字で曜日・月・`GMT` に決める。どれでもなければ文字列全体が読めない。
//! - 2 番目の語が英字なら asctime の順 (曜日・月・日・時・分・秒・年)、数なら曜日・日・月・年・時・分・秒の順。
//! - 語が 2 個より少なければ今の日時。4 個より少なければ時・分・秒は今の値。他の欄は無ければ 0。
//! - 年は 80 より小さければ 2000、80 から 99 は 1900 を足す。
//! - 日は 31、時は 23、分と秒は 59 までで正しい。月と年は確かめない。

use sake_kernel32_core::clock::calendar;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::args::Number;

use crate::http::Kind;
use crate::http::strings::{put, read};

/// SYSTEMTIME の欄 (年・月・曜日・日・時・分・秒・ミリ秒)。
pub type Fields = [u16; 8];

/// 日時の文字列の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// 欄。`valid` が偽なら、欄は書くが関数は失敗する。
    Read {
        /// 読んだ欄。
        fields: Fields,
        /// 日・時・分・秒が範囲にある。
        valid: bool,
    },
    /// 知らない英字の語がある。
    Unknown,
}

/// 語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    Number(u32),
    Name(u32),
}

/// 語の数の上限。
const MOST_TOKENS: usize = 8;
/// `GMT` と `UTC` の語の値。
const ZONE: u32 = 0xFFFF_FFFD;

/// 英字の並びの値。頭の文字だけで決まるものは後ろを見ない。
fn named(word: &[u8]) -> Option<u32> {
    let letter = |at: usize| word.get(at).map(u8::to_ascii_lowercase);
    match letter(0)? {
        b'd' => Some(12),
        b'g' | b'u' => Some(ZONE),
        b'n' => Some(11),
        b'o' => Some(10),
        b'w' => Some(3),
        b'a' => match letter(1)? {
            b'p' => Some(4),
            b'u' => Some(8),
            _ => None,
        },
        b'f' => match letter(1)? {
            b'e' => Some(2),
            b'r' => Some(5),
            _ => None,
        },
        b's' => match letter(1)? {
            b'a' => Some(6),
            b'e' => Some(9),
            b'u' => Some(0),
            _ => None,
        },
        b't' => match letter(1)? {
            b'h' => Some(4),
            b'u' => Some(2),
            _ => None,
        },
        b'j' => match (letter(1)?, letter(2)) {
            (b'a', _) => Some(1),
            (b'u', Some(b'n')) => Some(6),
            (b'u', Some(b'l')) => Some(7),
            _ => None,
        },
        b'm' => match (letter(1)?, letter(2)) {
            (b'o', _) => Some(1),
            (b'a', Some(b'r')) => Some(3),
            (b'a', Some(b'y')) => Some(5),
            _ => None,
        },
        _ => None,
    }
}

/// 文字列を語にする。読めない英字の語があれば `None`。
fn tokens(text: &[u8]) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut at = 0;
    while out.len() < MOST_TOKENS {
        let Some(&first) = text.get(at) else { break };
        let start = at;
        at = at.saturating_add(1);
        if first.is_ascii_digit() {
            let mut value = u32::from(first.wrapping_sub(b'0'));
            while let Some(&next) = text.get(at) {
                if !next.is_ascii_digit() {
                    break;
                }
                value = value.wrapping_mul(10).wrapping_add(u32::from(next.wrapping_sub(b'0')));
                at = at.saturating_add(1);
            }
            out.push(Token::Number(value));
        } else if first.is_ascii_alphabetic() {
            while text.get(at).is_some_and(u8::is_ascii_alphabetic) {
                at = at.saturating_add(1);
            }
            out.push(Token::Name(named(text.get(start..at)?)?));
        }
    }
    Some(out)
}

/// FILETIME `now` の欄。
#[must_use]
pub fn fields_of(now: u64) -> Fields {
    let mut fields = [0u16; 8];
    for (slot, pair) in fields.iter_mut().zip(calendar(now).as_chunks::<2>().0) {
        *slot = u16::from_le_bytes(*pair);
    }
    fields
}

/// 語の値の下位 16 ビット。
const fn low(value: u32) -> u16 {
    let [first, second, ..] = value.to_le_bytes();
    u16::from_le_bytes([first, second])
}

/// 年の欄の 2 桁の書き方を 4 桁にする。
const fn full_year(year: u16) -> u16 {
    match year {
        0..80 => year.saturating_add(2000),
        80..100 => year.saturating_add(1900),
        _ => year,
    }
}

/// 文字列 `text` を、今 `now` (FILETIME) として読む。
///
/// # 契約
/// - 後: 上の通り @test(dates_are_read_like_windows) @test(any_text_reads_without_panic)
#[must_use]
pub fn parse(text: &[u8], now: u64) -> Reading {
    let Some(words) = tokens(text) else { return Reading::Unknown };
    let today = fields_of(now);
    if words.len() < 2 {
        return Reading::Read { fields: today, valid: true };
    }
    let mut value = [0u16; MOST_TOKENS];
    for (slot, word) in value.iter_mut().zip(&words) {
        let (Token::Number(number) | Token::Name(number)) = *word;
        *slot = low(number);
    }
    let [weekday, second, third, fourth, fifth, sixth, seventh, _] = value;
    let (month, day, year, mut hour, mut minute, mut seconds) = if matches!(words.get(1), Some(Token::Name(_))) {
        (second, third, seventh, fourth, fifth, sixth)
    } else {
        (third, second, fourth, fifth, sixth, seventh)
    };
    if words.len() < 4 {
        let [.., at_hour, at_minute, at_second, _] = today;
        (hour, minute, seconds) = (at_hour, at_minute, at_second);
    }
    let valid = day <= 31 && hour <= 23 && minute <= 59 && seconds <= 59;
    Reading::Read { fields: [full_year(year), month, weekday, day, hour, minute, seconds, 0], valid }
}

/// 日時の関数が借りる状態。
pub struct Timing<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 今 (FILETIME)。
    pub now: u64,
}

/// `InternetTimeToSystemTime(文字列, SYSTEMTIME, 予約)`。
fn to_system_time(mut state: Timing<'_>, (text, out, reserved): (Va, Va, Number), kind: Kind) -> Result<Answer, Halt> {
    let invalid = Answer::fail(WinError::INVALID_PARAMETER, 0);
    if out.get() == 0 || reserved.0 != 0 {
        return Ok(invalid);
    }
    let reading = match read(&mut state.guest, text, kind)? {
        None => Reading::Read { fields: fields_of(state.now), valid: true },
        Some(text) => parse(&text, state.now),
    };
    let Reading::Read { fields, valid } = reading else { return Ok(invalid) };
    let bytes: Vec<u8> = fields.iter().flat_map(|field| field.to_le_bytes()).collect();
    put(&mut state.guest, out, &bytes)?;
    // 成功は最後のエラーを変えない
    Ok(if valid { Answer::new(1) } else { invalid })
}

/// `InternetTimeToSystemTimeA`。
///
/// # Errors
///
/// 読み書きできない番地。
pub fn time_a(state: Timing<'_>, args: (Va, Va, Number)) -> Result<Answer, Halt> {
    to_system_time(state, args, Kind::Ansi)
}

/// `InternetTimeToSystemTimeW`。
///
/// # Errors
///
/// 読み書きできない番地。
pub fn time_w(state: Timing<'_>, args: (Va, Va, Number)) -> Result<Answer, Halt> {
    to_system_time(state, args, Kind::Wide)
}

#[cfg(test)]
mod tests;
