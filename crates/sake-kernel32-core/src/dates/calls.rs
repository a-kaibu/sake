//! 日付と時刻の文字列 (kernel32 の `GetDateFormatA`・`GetDateFormatW`・`GetTimeFormatA`・`GetTimeFormatW`)。
//!
//! 全て Windows 実機 (guest/datefmt.golden・guest/eradate.golden) で測った。地域は英語 (米国)・日本語 (日本) と地域によらない 0x7F。
//! - 断る順は、大きさと地域の ERROR_INVALID_PARAMETER、A 版の書式の読み、旗の ERROR_INVALID_FLAGS、日付か時刻と 256 単位からの書式の ERROR_INVALID_PARAMETER。
//! - A 版は答えが 128 文字から最後のエラーを 0 にする。
//! - 日付の関数は日付の欄だけ、時刻の関数は時刻の欄だけを確かめる。曜日の欄は見ずに日付から決める。秒は 60 まで受け付ける。
//! - 書式を渡すと、書式を選ぶ旗 (短い・長い・年と月・利用者の上書きを使わない) は渡せない。
//! - 地域の別の暦の旗は、日本語では和暦の書式と元号に、英語では英語のグレゴリオ暦の書式にする。元号を初めて読むと最後のエラーを 0 にする。
//! - 読む向きの印は各々の書式の文字の前に置く。A 版は自動の旗だけを受け付け、印は `?` になる。
//! - 入れ物が足りなければ 0 と ERROR_INSUFFICIENT_BUFFER で、A 版は収まるバイトまで書き、W 版は何も書かない。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::clock::{calendar, to_local};
use crate::codepage::cp932::{self, Invalid};
use crate::codepage::western::western_fit;
use crate::codepage::{CodePage, cp932_bytes, wide};
use crate::dates::flags::{Call, DateFlags, USE_DEFAULT_CODE_PAGE, date_flags, time_flags};
use crate::dates::render::{Clock, Date, Language, Omit, Time};

#[cfg(test)]
mod tests;

/// 書式と答えの長さの上限と、A 版が最後のエラーを変え始める長さ (終わりの 0 を含まない単位の数)。
const TEXT_LIMIT: usize = 256;
const HEAP_ANSWER: usize = 128;
/// 地域の番号の予約のビット。
const RESERVED_LOCALE: u32 = 0xFFF0_0000;
/// 書式の文字列の上限。
const MAX_TEXT: usize = 0x7FFF;

/// 壁時計の今。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    /// UTC の FILETIME。
    pub utc: u64,
    /// 地方時のずれ (分)。
    pub bias: i32,
}

/// 日付と時刻の文字列の関数の触る所。
pub trait DateTexts {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 壁時計の今。
    fn wall(&mut self) -> Wall;

    /// 元号を読んだことがあるか。
    fn eras_read(&mut self) -> &mut bool;
}

/// 関数の引数。
pub type Args = (LocaleNumber, Flags, Va, Va, Va, DataLength);

/// 文字にするもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// 日付。
    Date,
    /// 時刻。
    Time,
}

/// 文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chars {
    /// A 版。
    Ansi,
    /// W 版。
    Wide,
}

/// 旗と書式から決まる、文字の作り方。
enum Plan {
    /// 日付。
    Date(DateFlags),
    /// 時刻 (省く部分と、24 時間にするか)。
    Time(Omit, bool),
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 0 を返して最後のエラーを `error` にする答え。
const fn failed(error: WinError) -> Answer {
    Answer::fail(error, 0)
}

/// 地域の番号 `locale` の言葉とコードページ。`acp` は既定の ANSI コードページ。
///
/// 予約のビットのある番号は `Ok(Err)`、測っていない地域は扱わない使い方。既定の番号 (0x400・0x800・0) は `acp` の地域。
fn language_of(locale: u32, acp: CodePage) -> Result<Result<(Language, CodePage), WinError>, Halt> {
    Ok(match locale {
        0x0409 => Ok((Language::English, CodePage::Western)),
        0x0411 => Ok((Language::Japanese, CodePage::Japanese)),
        0x007F => Ok((Language::Invariant, CodePage::Western)),
        0 | 0x0400 | 0x0800 => Ok(match acp {
            CodePage::Western => (Language::English, CodePage::Western),
            CodePage::Japanese => (Language::Japanese, CodePage::Japanese),
        }),
        0xFFFF => Err(WinError::INVALID_PARAMETER),
        _ if locale & RESERVED_LOCALE != 0 => Err(WinError::INVALID_PARAMETER),
        _ => return Err(refused(Kernel32Case::DateLocaleUnmeasured)),
    })
}

/// A 版の書式の番地 `at` の文字列を、コードページ `code_page` から UTF-16 にする。NULL は `None`。
///
/// 変換は MultiByteToWideChar の置き換えの変換の単位 (932 の終わりの先頭のバイトだけの文字は U+30FB)。
fn ansi_format(state: &mut dyn DateTexts, code_page: CodePage, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let Some(bytes) = state.guest().c_string(at, MAX_TEXT.saturating_add(1))? else {
        return Err(refused(Kernel32Case::TextTooLong));
    };
    let units = match code_page {
        CodePage::Western => wide(&bytes, code_page),
        CodePage::Japanese => cp932::decode(&bytes, Invalid::Replace).ok(),
    };
    units.map(Some).ok_or_else(|| refused(Kernel32Case::NameUnreadableIn932))
}

/// W 版の書式の番地 `at` の文字列。NULL は `None`。
fn wide_format(state: &mut dyn DateTexts, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    state.guest().wide_string(at, MAX_TEXT)?.map(Some).ok_or_else(|| refused(Kernel32Case::TextTooLong))
}

/// SYSTEMTIME の番地 `at` の欄 (年・月・曜日・日・時・分・秒・ミリ秒)。NULL は壁時計の今の地方時。
///
/// 時刻は後ろの半分だけを読み、前の 4 つは 0。
fn moment(state: &mut dyn DateTexts, what: What, at: Va) -> Result<[u64; 8], Halt> {
    let bytes: [u8; 16] = if at.get() == 0 {
        let wall = state.wall();
        calendar(to_local(wall.utc, wall.bias))
    } else if what == What::Time {
        let late: [u8; 8] = state.guest().read(at.wrapping_add(8))?;
        let mut whole = [0; 16];
        for (slot, byte) in whole.iter_mut().skip(8).zip(late) {
            *slot = byte;
        }
        whole
    } else {
        state.guest().read(at)?
    };
    let mut fields = [0_u64; 8];
    for (field, pair) in fields.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *field = u64::from(u16::from_le_bytes(*pair));
    }
    Ok(fields)
}

/// 四つの関数の手順。成功は書いた長さ (終わりの 0 を含む) で、大きさ 0 なら書かずに長さだけを返す。
fn format(state: &mut dyn DateTexts, what: What, chars: Chars, (locale, flags, when, format, text, size): Args) -> Result<Answer, Halt> {
    if size.0.cast_signed() < 0 || (text.get() == 0 && size.0 != 0) {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    let acp = state.code_page();
    let (language, code_page) = match language_of(locale.0, acp)? {
        Ok((language, own)) => (language, if flags.0 & USE_DEFAULT_CODE_PAGE == 0 { own } else { acp }),
        Err(error) => return Ok(failed(error)),
    };
    let narrow = match chars {
        Chars::Ansi => ansi_format(state, code_page, format)?,
        Chars::Wide => None,
    };
    let given = format.get() != 0;
    let plan = match what {
        What::Date => date_flags(flags.0, Call { given, wide: chars == Chars::Wide }).map(Plan::Date),
        What::Time => time_flags(flags.0, given).map(|(omit, twenty_four)| Plan::Time(omit, twenty_four)),
    };
    let Some(plan) = plan else { return Ok(failed(WinError::INVALID_FLAGS)) };
    let pattern = match chars {
        Chars::Wide => wide_format(state, format)?,
        Chars::Ansi => narrow,
    };
    let [year, month, _, day, hour, minute, second, milliseconds] = moment(state, what, when)?;
    let length = match &pattern {
        Some(units) => units.len(),
        None => 0,
    };
    if length >= TEXT_LIMIT {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    let mut eras = false;
    let answer = match plan {
        Plan::Date(DateFlags { style, eras: wanted, mark }) => {
            let Some(date) = Date::checked(Date { year, month, day }) else { return Ok(failed(WinError::INVALID_PARAMETER)) };
            eras = wanted && language == Language::Japanese;
            date.render(&pattern.absent_with(Absent::Omitted, || language.date_format(style, wanted)), language, eras, mark)
        }
        Plan::Time(omit, twenty_four) => {
            let Some(time) = Time::checked(Clock { hour, minute, second, milliseconds }) else { return Ok(failed(WinError::INVALID_PARAMETER)) };
            time.render(&pattern.absent_with(Absent::Omitted, || language.time_format()), language, twenty_four, omit)
        }
    };
    if answer.len() >= TEXT_LIMIT {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    let first_eras = eras && !*state.eras_read();
    *state.eras_read() |= eras;
    let cleared = first_eras || (chars == Chars::Ansi && answer.len() >= HEAP_ANSWER);
    let written = write(state, chars, code_page, &answer, (text, size))?;
    Ok(match (cleared, written.error) {
        (true, None) => Answer { error: Some(WinError::SUCCESS), ..written },
        _ => written,
    })
}

/// 作った文字 `text` を入れ物 `out` (大きさは文字の形の単位) に書いて答える。
///
/// 大きさ 0 なら終わりの 0 を含む長さだけを返す。収まらなければ 0 と ERROR_INSUFFICIENT_BUFFER で、A 版は収まるバイトまで書く。
fn write(state: &mut dyn DateTexts, chars: Chars, code_page: CodePage, text: &[u16], (out, size): (Va, DataLength)) -> Result<Answer, Halt> {
    let (bytes, count) = match chars {
        Chars::Wide => {
            let bytes: Vec<u8> = text.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect();
            (bytes, text.len().saturating_add(1))
        }
        Chars::Ansi => {
            let mut bytes = match code_page {
                CodePage::Western => text.iter().map(|unit| western_fit(*unit)).collect::<Vec<u8>>(),
                CodePage::Japanese => cp932_bytes(text),
            };
            bytes.push(0);
            let count = bytes.len();
            (bytes, count)
        }
    };
    let needed = u32::try_from(count).map_err(|_| refused(Kernel32Case::TextTooLong))?;
    if size.0 == 0 {
        return Ok(Answer::new(needed));
    }
    if needed > size.0 {
        let room = usize::try_from(size.0).map_err(|_| refused(Kernel32Case::TextTooLong))?;
        if chars == Chars::Ansi {
            state.guest().write(out, bytes.get(..room).absent_default(Absent::PastEnd))?;
        }
        return Ok(failed(WinError::INSUFFICIENT_BUFFER));
    }
    state.guest().write(out, &bytes)?;
    Ok(Answer::new(needed))
}

/// `GetDateFormatA(地域, 旗, 日付, 書式, 入れ物, 大きさ)`。
///
/// # Errors
/// 読み書きできない番地はアクセス違反、測っていない地域と読めない書式は扱わない使い方。
pub fn get_date_format_a(state: &mut dyn DateTexts, args: Args) -> Result<Answer, Halt> {
    format(state, What::Date, Chars::Ansi, args)
}

/// `GetDateFormatW(地域, 旗, 日付, 書式, 入れ物, 大きさ)`。
///
/// # Errors
/// [`get_date_format_a`] と同じ。
pub fn get_date_format_w(state: &mut dyn DateTexts, args: Args) -> Result<Answer, Halt> {
    format(state, What::Date, Chars::Wide, args)
}

/// `GetTimeFormatA(地域, 旗, 時刻, 書式, 入れ物, 大きさ)`。
///
/// # Errors
/// [`get_date_format_a`] と同じ。
pub fn get_time_format_a(state: &mut dyn DateTexts, args: Args) -> Result<Answer, Halt> {
    format(state, What::Time, Chars::Ansi, args)
}

/// `GetTimeFormatW(地域, 旗, 時刻, 書式, 入れ物, 大きさ)`。
///
/// # Errors
/// [`get_date_format_a`] と同じ。
pub fn get_time_format_w(state: &mut dyn DateTexts, args: Args) -> Result<Answer, Halt> {
    format(state, What::Time, Chars::Wide, args)
}
