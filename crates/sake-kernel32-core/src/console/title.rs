//! コンソールの題名 (kernel32 の `SetConsoleTitleA`・`W`、`GetConsoleTitleA`・`W`)。
//!
//! 題名はコンソールの持ち物で、同じコンソールを使うプロセスに同じものが見える。A の関数は、出力でなく入力のコードページで
//! 変換する。答えの形は W と A で違う (Windows 実機 guest/contitle.golden)。

mod cases;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_winapi::args::DataLength;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

pub use cases::TitleCase;

use crate::codepage::cp932::Invalid;
use crate::codepage::oem437::{oem437_byte, oem437_unit};
use crate::codepage::{CodePage, encode_into, utf8, widen};
use crate::console::{Screen, Side};

const FALSE: u32 = 0;
const TRUE: u32 = 1;

/// 題名の関数の触る所。
pub trait Titled {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 呼んだプロセスのコンソール (持たなければ `None`)。
    fn screen(&mut self) -> Option<&mut Screen>;
}

fn refused(case: TitleCase) -> Halt {
    Halt::Refused(case.into())
}

/// 入力のコードページ `page` のバイトの列を UTF-16 にする。
///
/// # 契約
/// - 拒む: 扱わないコードページ
/// - 後: そのコードページの、変換できない列を置き換える変換の単位 @test(bytes_come_back_in_every_page) @test(sake::guests contitle::the_default_host_matches_windows)
fn decoded(page: u32, bytes: &[u8]) -> Result<Vec<u16>, TitleCase> {
    match page {
        932 => widen(bytes, CodePage::Japanese, Invalid::Replace).ok_or(TitleCase::Shape),
        1252 => widen(bytes, CodePage::Western, Invalid::Replace).ok_or(TitleCase::Shape),
        437 => Ok(bytes.iter().map(|&byte| oem437_unit(byte)).collect()),
        65001 => Ok(utf8::decode(bytes, None).units),
        _ => Err(TitleCase::CodePage),
    }
}

/// 437 に無い文字のうち、置き換えが `?` と分かる文字 (€ と仮名と漢字)。
const fn asks_437(unit: u16) -> bool {
    matches!(unit, 0x20AC | 0x3040..=0x30FF | 0x4E00..=0x9FFF)
}

/// UTF-16 の題名を、入力のコードページ `page` のバイトにする。
///
/// # 契約
/// - 拒む: 扱わないコードページと、437 に無く置き換えを測っていない文字
/// - 後: そのコードページの、最も近い文字へ寄せる変換のバイト (できなければ `?`) @test(bytes_come_back_in_every_page) @test(sake::guests contitle::the_default_host_matches_windows)
fn encoded(page: u32, units: &[u16]) -> Result<Vec<u8>, TitleCase> {
    let table = |page| encode_into(units, page, true, b'?', None).bytes.to_vec();
    match page {
        932 => Ok(table(CodePage::Japanese)),
        1252 => Ok(table(CodePage::Western)),
        437 => units.iter().map(|&unit| oem437_byte(unit).or(asks_437(unit).then_some(b'?')).ok_or(TitleCase::Unmapped437)).collect(),
        65001 => Ok(utf8::encode(units, None).bytes),
        _ => Err(TitleCase::CodePage),
    }
}

/// `SetConsoleTitle` の共通の手順。
///
/// # 契約
/// - 拒む: コンソールの無いプロセスの NULL の題名、扱わないコードページ
/// - 後: コンソールが無ければ FALSE と ERROR_INVALID_HANDLE。NULL は FALSE と ERROR_INVALID_ACCESS で何も変えない。他は題名を置いて TRUE @test(sake::guests contitle::the_default_host_matches_windows)
fn rename(state: &mut dyn Titled, encoding: Encoding, title: Va) -> Result<Answer, Halt> {
    let Some(page) = state.screen().map(|screen| screen.pages.page(Side::Input)) else {
        if title.get() == 0 {
            return Err(refused(TitleCase::NoConsoleNull));
        }
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    };
    if title.get() == 0 {
        return Ok(Answer::fail(WinError::code::<12>(), FALSE));
    }
    let mut guest = state.guest();
    let units = match encoding {
        Encoding::Wide => guest.wide_string(title, usize::MAX)?,
        Encoding::Ansi => match guest.c_string(title, usize::MAX)? {
            Some(bytes) => Some(decoded(page, &bytes).map_err(refused)?),
            None => None,
        },
    };
    let units = units.ok_or_else(|| refused(TitleCase::Shape))?;
    if let Some(screen) = state.screen() {
        screen.title = Some(units);
    }
    Ok(Answer::new(TRUE))
}

/// `GetConsoleTitle` の入れ物に書くものと返す長さ。
#[derive(Debug, PartialEq, Eq)]
struct Copied {
    /// 書くバイト。
    bytes: Vec<u8>,
    /// 返す長さ (バイトか単位の数)。
    length: usize,
}

/// `size` 単位の入れ物へ、単位の列 `units` を写す (W の形)。
///
/// # 契約
/// - 後: 入れ物が 0 なら何も書かず 0。他は入るだけの単位と 0 を書き、題名の全体の長さを返す @test(wide_titles_are_cut_with_a_terminator)
fn copied_wide(units: &[u16], size: usize) -> Copied {
    let Some(room) = size.checked_sub(1) else { return Copied { bytes: Vec::new(), length: 0 } };
    let bytes = units.iter().take(room).chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
    Copied { bytes, length: units.len() }
}

/// `size` バイトの入れ物へ、バイトの列 `title` を写す (A の形)。
///
/// # 契約
/// - 後: 入れ物が 0 か題名が空なら何も書かず 0。入りきらなければ 0 を一つ書いて 0。丁度なら終わりの 0 を付けずに全て、余れば 0 を付けて全てを書き、長さを返す @test(narrow_titles_are_all_or_nothing)
fn copied_narrow(title: &[u8], size: usize) -> Copied {
    if size == 0 || title.is_empty() {
        return Copied { bytes: Vec::new(), length: 0 };
    }
    if title.len() > size {
        return Copied { bytes: vec![0], length: 0 };
    }
    let bytes = title.iter().copied().chain((title.len() < size).then_some(0)).collect();
    Copied { bytes, length: title.len() }
}

/// `GetConsoleTitle` の共通の手順。
///
/// # 契約
/// - 拒む: コンソールの無いプロセスの NULL の入れ物、扱わないコードページと文字。書けない入れ物はアクセス違反
/// - 後: コンソールが無ければ 0 と ERROR_INVALID_HANDLE。大きさのある NULL の入れ物は 0 と ERROR_NOACCESS。他は [`copied_wide`] か [`copied_narrow`] を書いて返し、最後のエラーは変えない @test(sake::guests contitle::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
fn title_of(state: &mut dyn Titled, encoding: Encoding, (buffer, size): (Va, DataLength)) -> Result<Answer, Halt> {
    let held = state.screen().map(|screen| (screen.pages.page(Side::Input), screen.title.clone().absent(Absent::NotFound, Vec::new())));
    let Some((page, units)) = held else {
        if buffer.get() == 0 {
            return Err(refused(TitleCase::NoConsoleNull));
        }
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    };
    let size = usize::try_from(size.0).map_err(|_| refused(TitleCase::Shape))?;
    if buffer.get() == 0 {
        return Ok(if size == 0 { Answer::new(0) } else { Answer::fail(WinError::NULL_OUTPUT, 0) });
    }
    let copied = match encoding {
        Encoding::Wide => copied_wide(&units, size),
        Encoding::Ansi => copied_narrow(&encoded(page, &units).map_err(refused)?, size),
    };
    state.guest().write(buffer, &copied.bytes)?;
    Ok(Answer::new(u32::try_from(copied.length).map_err(|_| refused(TitleCase::Shape))?))
}

/// `SetConsoleTitleA(題名)`。
///
/// # 契約
/// - 後: [`rename`] の返事 @test(sake::guests contitle::the_default_host_matches_windows)
///
/// # Errors
/// [`rename`] の拒むもの。
pub fn set_console_title_a(state: &mut dyn Titled, (title,): (Va,)) -> Result<Answer, Halt> {
    rename(state, Encoding::Ansi, title)
}

/// `SetConsoleTitleW(題名)`。
///
/// # 契約
/// - 後: [`rename`] の返事 @test(sake::guests contitle::the_default_host_matches_windows)
///
/// # Errors
/// [`rename`] の拒むもの。
pub fn set_console_title_w(state: &mut dyn Titled, (title,): (Va,)) -> Result<Answer, Halt> {
    rename(state, Encoding::Wide, title)
}

/// `GetConsoleTitleA(入れ物, 大きさ)`。
///
/// # 契約
/// - 後: [`title_of`] の返事 @test(sake::guests contitle::the_default_host_matches_windows)
///
/// # Errors
/// [`title_of`] の拒むもの。
pub fn get_console_title_a(state: &mut dyn Titled, asked: (Va, DataLength)) -> Result<Answer, Halt> {
    title_of(state, Encoding::Ansi, asked)
}

/// `GetConsoleTitleW(入れ物, 大きさ)`。
///
/// # 契約
/// - 後: [`title_of`] の返事 @test(sake::guests contitle::the_default_host_matches_windows)
///
/// # Errors
/// [`title_of`] の拒むもの。
pub fn get_console_title_w(state: &mut dyn Titled, asked: (Va, DataLength)) -> Result<Answer, Halt> {
    title_of(state, Encoding::Wide, asked)
}
