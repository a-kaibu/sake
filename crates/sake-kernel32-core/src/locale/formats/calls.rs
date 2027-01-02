//! `GetNumberFormatEx`・`W`・`A` と `GetCurrencyFormatEx`・`W`・`A`。書式の決まりは [`super`]。
//!
//! Windows の CI で測った規則 (guest/numfmt.golden):
//!
//! - 旗は LOCALE_NOUSEROVERRIDE と LOCALE_USE_CP_ACP だけで、書式を渡すときの NOUSEROVERRIDE は ERROR_INVALID_FLAGS。
//! - 表に無い正しい形の名前は不変の地域。名前の形でないものと、番号の表に無い地域は ERROR_INVALID_PARAMETER。
//! - A 版は地域の ANSI コードページで書き、足りなければ入る分を書いて ERROR_INSUFFICIENT_BUFFER。W 版は何も書かない。

#[cfg(test)]
mod tests;

use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Currency, Number, Style, currency_of, number_of, parse, write_currency, write_number};
use crate::codepage::{CodePage, encode_into};
use crate::locale::by_name::{ByName, by_name};
use crate::locale::calls::threads::locale_of;
use crate::locale::numbered;

const NOUSEROVERRIDE: u32 = 0x8000_0000;
const USE_CP_ACP: u32 = 0x4000_0000;
/// 値の文字数の上限。
const VALUE_MOST: usize = 1024;
/// 地域の名前の文字数の上限。
const NAME_MOST: usize = 85;
/// 区切りの文字数の上限 (終わりの 0 を除く)。
const SEPARATOR_MOST: usize = 3;
/// 通貨の記号の文字数の上限。
const SYMBOL_MOST: usize = 12;

sake_core::cases! {
    /// 数と通貨の書式の関数の、扱わない使い方。
    FormatCase {
        Locale = "測っていない地域の数と通貨の書式",
        AcpWithFormat = "書式と LOCALE_USE_CP_ACP の組",
        NoValue = "値の番地が 0",
        LongText = "長すぎる値か名前か記号",
        Buffer = "負の大きさか、大きさのある NULL の入れ物",
        NarrowFormat = "A 版の書式の指定",
        CodePage = "932 と 1252 でないコードページの地域の A 版",
    }
}

/// 書式の関数の借りる状態。
pub struct Formatting<'a> {
    /// 実行の設定の ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 数か通貨か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Number,
    Currency,
}

/// 文字の幅と、地域の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Named(Va),
    Wide(LocaleNumber),
    Narrow(LocaleNumber),
}

/// 読んだ書式。
enum Wanted {
    Number(Number),
    Currency(Currency),
}

/// (旗, 値, 書式, 入れ物, 大きさ)。
type Rest = (Flags, Va, Va, Va, DataLength);

fn refused(case: FormatCase) -> Halt {
    Halt::Refused(case.into())
}

const fn invalid(error: WinError) -> Answer {
    Answer::fail(error, 0)
}

/// 地域の番号。`Err` は最後のエラー。
fn locale_id(state: &mut Formatting<'_>, form: Form) -> Result<Result<u32, WinError>, Halt> {
    let id = match form {
        Form::Named(name) if name.get() == 0 => locale_of(state.code_page),
        Form::Named(name) => {
            let units = state.guest.wide_string(name, NAME_MOST)?.ok_or_else(|| refused(FormatCase::LongText))?;
            match by_name(&units) {
                ByName::Default => locale_of(state.code_page),
                ByName::Invariant | ByName::Unknown => 0x7F,
                ByName::Listed(Some(id)) => id,
                ByName::Listed(None) => return Err(refused(FormatCase::Locale)),
                ByName::Bad => return Ok(Err(WinError::INVALID_PARAMETER)),
            }
        }
        Form::Wide(LocaleNumber(id)) | Form::Narrow(LocaleNumber(id)) => {
            if matches!(id, 0 | 0x400 | 0x800) {
                locale_of(state.code_page)
            } else if number_of(id).is_none() && numbered(id).is_none() {
                return Ok(Err(WinError::INVALID_PARAMETER));
            } else {
                id
            }
        }
    };
    Ok(Ok(id))
}

/// 書式の構造の中の文字列。長さと数字の決まりに合わなければ `None`。
fn separator(state: &mut Formatting<'_>, at: u32, least: usize, most: usize) -> Result<Option<Vec<u16>>, Halt> {
    if at == 0 {
        return Ok(None);
    }
    let text = state.guest.wide_string(Va::new(at), SYMBOL_MOST.saturating_add(1))?;
    Ok(text.filter(|text| (least..=most).contains(&text.len()) && !text.iter().any(|unit| (0x30..=0x39).contains(unit))))
}

/// `NUMBERFMTW`・`CURRENCYFMTW` を読む。範囲の外の値は `None`。
fn custom(state: &mut Formatting<'_>, kind: Kind, at: Va) -> Result<Option<Wanted>, Halt> {
    let [digits, leading_zero, grouping, decimal, thousand, negative] = state.guest.words(at)?;
    let (Some(decimal), Some(thousand)) = (separator(state, decimal, 1, SEPARATOR_MOST)?, separator(state, thousand, 0, SEPARATOR_MOST)?) else { return Ok(None) };
    if digits > 9 || leading_zero > 1 {
        return Ok(None);
    }
    let style = Style { digits, leading_zero: leading_zero == 1, grouping, decimal, thousand };
    Ok(match kind {
        Kind::Number => (negative <= 4).then_some(Wanted::Number(Number { style, negative })),
        Kind::Currency => {
            let [positive, symbol] = state.guest.words(at.wrapping_add(24))?;
            if symbol == 0 {
                return Ok(None);
            }
            let symbol = state.guest.wide_string(Va::new(symbol), SYMBOL_MOST)?.ok_or_else(|| refused(FormatCase::LongText))?;
            (negative <= 15 && positive <= 3).then(|| Wanted::Currency(Currency { style, positive, negative, symbol: symbol.clone() }))
        }
    })
}

/// 地域 `id` の ANSI コードページ。
const fn ansi_of(id: u32) -> Option<CodePage> {
    match id {
        0x411 => Some(CodePage::Japanese),
        0x7F | 0x407 | 0x409 | 0x40C | 0x410 | 0x416 | 0x809 | 0xC0A => Some(CodePage::Western),
        _ => None,
    }
}

/// 値の文字列を読む。
fn value_units(state: &mut Formatting<'_>, form: Form, at: Va) -> Result<Vec<u16>, Halt> {
    if at.get() == 0 {
        return Err(refused(FormatCase::NoValue));
    }
    let units = if matches!(form, Form::Narrow(_)) {
        state.guest.c_string(at, VALUE_MOST)?.map(|bytes| bytes.iter().map(|&byte| u16::from(byte)).collect())
    } else {
        state.guest.wide_string(at, VALUE_MOST)?
    };
    units.ok_or_else(|| refused(FormatCase::LongText))
}

/// 結果 `text` を入れ物へ書く。
fn put(state: &mut Formatting<'_>, narrow: Option<CodePage>, text: &[u16], (out, size): (Va, DataLength)) -> Result<Answer, Halt> {
    let ended: Vec<u16> = text.iter().copied().chain([0]).collect();
    let bytes: Vec<u8> = match narrow {
        Some(page) => encode_into(&ended, page, true, b'?', None).bytes.to_vec(),
        None => ended.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
    };
    let needed = if narrow.is_some() { bytes.len() } else { ended.len() };
    let needed = u32::try_from(needed).map_err(|_| refused(FormatCase::LongText))?;
    if size.0 == 0 {
        return Ok(Answer::new(needed));
    }
    if size.0 < needed {
        if narrow.is_some() {
            let (head, _) = bytes.split_at_checked(sake_num::host_len(size.0)).ok_or_else(|| refused(FormatCase::LongText))?;
            state.guest.write(out, head)?;
        }
        return Ok(invalid(WinError::INSUFFICIENT_BUFFER));
    }
    state.guest.write(out, &bytes)?;
    Ok(Answer::new(needed))
}

fn formatted(mut state: Formatting<'_>, kind: Kind, form: Form, (flags, value, format, out, size): Rest) -> Result<Answer, Halt> {
    if flags.0 & !(NOUSEROVERRIDE | USE_CP_ACP) != 0 || (format.get() != 0 && flags.0 & NOUSEROVERRIDE != 0) {
        return Ok(invalid(WinError::INVALID_FLAGS));
    }
    if format.get() != 0 && flags.0 & USE_CP_ACP != 0 {
        return Err(refused(FormatCase::AcpWithFormat));
    }
    if size.0.cast_signed() < 0 || (out.get() == 0 && size.0 != 0) {
        return Err(refused(FormatCase::Buffer));
    }
    let id = match locale_id(&mut state, form)? {
        Ok(id) => id,
        Err(error) => return Ok(invalid(error)),
    };
    let narrow = match form {
        Form::Narrow(_) if flags.0 & USE_CP_ACP != 0 => Some(state.code_page),
        Form::Narrow(_) => Some(ansi_of(id).ok_or_else(|| refused(FormatCase::CodePage))?),
        Form::Named(_) | Form::Wide(_) => None,
    };
    let units = value_units(&mut state, form, value)?;
    let wanted = if format.get() == 0 {
        match kind {
            Kind::Number => number_of(id).map(Wanted::Number),
            Kind::Currency => currency_of(id).map(Wanted::Currency),
        }
        .ok_or_else(|| refused(FormatCase::Locale))?
    } else if narrow.is_some() {
        return Err(refused(FormatCase::NarrowFormat));
    } else {
        match custom(&mut state, kind, format)? {
            Some(wanted) => wanted,
            None => return Ok(invalid(WinError::INVALID_PARAMETER)),
        }
    };
    let Some(value) = parse(&units) else { return Ok(invalid(WinError::INVALID_PARAMETER)) };
    let text = match &wanted {
        Wanted::Number(number) => write_number(&value, number),
        Wanted::Currency(currency) => write_currency(&value, currency),
    }
    .ok_or_else(|| refused(FormatCase::Locale))?;
    put(&mut state, narrow, &text, (out, size))
}

/// `GetNumberFormatEx(名前, 旗, 値, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`FormatCase`] の使い方と読み書きできない引数は扱わない使い方
/// - 後: モジュールの説明の通り @test(a_number_reaches_the_buffer) @test(sake::guests numfmt::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_number_format_ex(state: Formatting<'_>, (name, flags, value, format, out, size): (Va, Flags, Va, Va, Va, DataLength)) -> Result<Answer, Halt> {
    formatted(state, Kind::Number, Form::Named(name), (flags, value, format, out, size))
}

/// `GetNumberFormatW(地域, 旗, 値, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`get_number_format_ex`] と同じ
/// - 後: 地域を番号で指す [`get_number_format_ex`] @test(a_number_reaches_the_buffer)
///
/// # Errors
/// 上の拒むもの。
pub fn get_number_format_w(state: Formatting<'_>, (locale, flags, value, format, out, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Answer, Halt> {
    formatted(state, Kind::Number, Form::Wide(locale), (flags, value, format, out, size))
}

/// `GetNumberFormatA(地域, 旗, 値, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`get_number_format_ex`] と同じ
/// - 後: 地域の ANSI コードページで書く [`get_number_format_w`] @test(a_number_reaches_the_buffer)
///
/// # Errors
/// 上の拒むもの。
pub fn get_number_format_a(state: Formatting<'_>, (locale, flags, value, format, out, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Answer, Halt> {
    formatted(state, Kind::Number, Form::Narrow(locale), (flags, value, format, out, size))
}

/// `GetCurrencyFormatEx(名前, 旗, 値, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`get_number_format_ex`] と同じ
/// - 後: 通貨の書式で書く [`get_number_format_ex`] @test(money_reaches_the_buffer) @test(sake::guests numfmt::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_currency_format_ex(state: Formatting<'_>, (name, flags, value, format, out, size): (Va, Flags, Va, Va, Va, DataLength)) -> Result<Answer, Halt> {
    formatted(state, Kind::Currency, Form::Named(name), (flags, value, format, out, size))
}

/// `GetCurrencyFormatW(地域, 旗, 値, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`get_number_format_ex`] と同じ
/// - 後: 通貨の書式で書く [`get_number_format_w`] @test(money_reaches_the_buffer)
///
/// # Errors
/// 上の拒むもの。
pub fn get_currency_format_w(state: Formatting<'_>, (locale, flags, value, format, out, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Answer, Halt> {
    formatted(state, Kind::Currency, Form::Wide(locale), (flags, value, format, out, size))
}

/// `GetCurrencyFormatA(地域, 旗, 値, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`get_number_format_ex`] と同じ
/// - 後: 通貨の書式で書く [`get_number_format_a`] @test(money_reaches_the_buffer)
///
/// # Errors
/// 上の拒むもの。
pub fn get_currency_format_a(state: Formatting<'_>, (locale, flags, value, format, out, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Answer, Halt> {
    formatted(state, Kind::Currency, Form::Narrow(locale), (flags, value, format, out, size))
}
