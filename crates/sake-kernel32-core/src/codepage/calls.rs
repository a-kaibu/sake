//! コードページの変換 (kernel32 の `MultiByteToWideChar`・`WideCharToMultiByte`・`IsDBCSLeadByteEx`・
//! `GetCPInfo`)。
//!
//! 変換するのはコードページ 932・1252・65001 で、表と関数の約束は Windows 実機の出力 (guest/cp932.golden・
//! guest/western.golden・guest/utf8conv.golden) から決めた。他のコードページは、実機で有無と `CPINFO` を測ったものだけを `GetCPInfo` が答え、
//! 無いと測ったものは ERROR_INVALID_PARAMETER にする。CP_ACP と CP_THREAD_ACP は実行の設定の既定の
//! ANSI コードページ ([`crate::codepage::CodePage`]、`GetACP` の値) を指す。CP_OEMCP と CP_MACCP は扱わない。
//!
//! 引数の誤りの順 (実機): コードページ・NULL の列・長さ 0・負の出力の長さ・NULL の出力先は
//! どれも ERROR_INVALID_PARAMETER で、フラグの誤り (ERROR_INVALID_FLAGS) より先に調べる。
//! 変換は一文字ずつ進み、出力先へ書きながら、変換できない列 (MB_ERR_INVALID_CHARS) や入れ物の
//! 不足に出会ったところで止まる (それまでに書いた文字は残る)。

use sake_winapi::args::{CharByte, CodePageNumber, DataLength};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::codepage::{CP932_INFO, CodePage, Page, cp932, page, resolved};
use crate::word::{FALSE, TRUE};

mod convert;
mod decode;
mod flags;
mod input;
#[cfg(test)]
mod tests;
mod unicode;

pub use convert::{multi_byte_to_wide_char, wide_char_to_multi_byte};
pub use input::{Length, length, read_bytes, read_units};

/// CP_UTF8。
const CP_UTF8: u32 = 65001;

/// 既定の ANSI コードページの名前 (CP_ACP・CP_THREAD_ACP)。
const ANSI_PAGES: [u32; 2] = [0, 3];

/// 英語の Windows の OEM コードページ。
const CP437: u32 = 437;

/// 変換の関数の触る所。
pub trait Conversions {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 呼んだスレッドで `code_page` の指す番号。Unicode だけの地域の CP_THREAD_ACP は `None`。
    fn thread_page(&self, code_page: u32) -> Option<u32>;
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 0 を返して最後のエラーを `error` にする答え。
const fn failed(error: WinError) -> Answer {
    Answer::fail(error, 0)
}

/// 変換の関数の扱うコードページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conversion {
    /// 932 か 1252。
    Table(CodePage),
    /// 65001 (UTF-8)。
    Utf8,
    /// 437 (英語の Windows の OEM)。
    Oem437,
    /// 実機に無いと測った番号 (ERROR_INVALID_PARAMETER)。
    Missing,
}

/// 変換の関数 (MultiByteToWideChar・WideCharToMultiByte) の引数で変換できるか。入力が NULL か長さ 0、
/// 出力の大きさが負、出力が NULL なのに大きさが正、実機に無いコードページなら ERROR_INVALID_PARAMETER の側。
///
/// # 契約
/// - 拒む: `conversion` の拒むもの
/// - 後: 変換できるならその変換、ERROR_INVALID_PARAMETER なら `None` @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
fn usable(state: &dyn Conversions, code_page: u32, (source, source_len, out, out_len): (Va, DataLength, Va, DataLength)) -> Result<Option<Conversion>, Halt> {
    let room = out_len.0.cast_signed();
    let invalid_parameter = source.get() == 0 || source_len.0 == 0 || room < 0 || (out.get() == 0 && room > 0);
    let conversion = conversion(named(state, code_page)?, state.code_page())?;
    Ok((conversion != Conversion::Missing && !invalid_parameter).then_some(conversion))
}

/// 呼び出したスレッドの渡したコードページの番号の指す番号 。
///
/// # 契約
/// - 拒む: Unicode だけの地域の CP_THREAD_ACP は `Unsupported`
/// - 後: CP_THREAD_ACP は設定した地域の ANSI コードページ、他は渡した番号 @test(sake::guests thrlocale::the_default_host_matches_windows)
fn named(state: &dyn Conversions, code_page: u32) -> Result<u32, Halt> {
    state.thread_page(code_page).ok_or(refused(Kernel32Case::UnicodeOnlyThreadLocale))
}

/// 変換の関数の扱うコードページを引く。
///
/// # 契約
/// - 拒む: `page` の拒むものと、測った 932・1252・65001 以外のコードページは `Unsupported`
/// - 後: 932、1252、65001、実機に無いと測った番号のどれか @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows) @test(sake::guests utf8conv::the_default_host_matches_windows)
fn conversion(code_page: u32, run: CodePage) -> Result<Conversion, Halt> {
    let number = resolved(code_page, run);
    match page(code_page, run).map_err(refused)? {
        Page::Cp932 => Ok(Conversion::Table(CodePage::Japanese)),
        Page::Measured(_) if number == CodePage::Western.number() => Ok(Conversion::Table(CodePage::Western)),
        Page::Measured(_) if number == CP437 => Ok(Conversion::Oem437),
        Page::Missing => Ok(Conversion::Missing),
        Page::Measured(_) if code_page == CP_UTF8 => Ok(Conversion::Utf8),
        Page::Measured(_) => Err(refused(Kernel32Case::ConversionOtherThan932)),
    }
}

/// 既定の ANSI コードページ。
///
/// # 契約
/// - 後: 実行の設定の既定の ANSI コードページ (932 か 1252) @test(sake::guests acp::the_default_host_matches_windows)
///
/// # Errors
/// 失敗しない。
pub fn get_acp(state: &mut dyn Conversions, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.code_page().number()))
}

/// 測った CPINFO の LeadByte の範囲 (下と上の組の並び。0 と 0 の組で終わる) に `byte` が入るか。
fn in_lead_ranges(ranges: &[u8; 12], byte: u8) -> bool {
    // 閉包で選ぶ繰り返し (`take_while`・`any`) と組の型紙は Flux が扱えないので、`for` で位置を読む。
    for &[low, high] in ranges.as_chunks::<2>().0 {
        if low == 0 && high == 0 {
            return false;
        }
        if low <= byte && byte <= high {
            return true;
        }
    }
    false
}

/// # 契約
/// - 拒む: IsDBCSLeadByteEx の扱わない使い方は `Unsupported`
/// - 後: IsDBCSLeadByteEx(CP_ACP, byte) と同じ値で、最後のエラーを変えない (guest/krkrboot.golden の lead.differ) @test(sake::translated guest::krkrboot::the_translated_run_matches_windows)
/// - 失敗: 変えうる state — IsDBCSLeadByteEx と同じ
///
/// # Errors
/// 測っていない地域は扱わない使い方。
pub fn is_dbcs_lead_byte(state: &mut dyn Conversions, (byte,): (CharByte,)) -> Result<Answer, Halt> {
    let [ansi, _] = ANSI_PAGES;
    is_dbcs_lead_byte_ex(state, (CodePageNumber(ansi), byte))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の IsDBCSLeadByteEx と同じ値と最後のエラーコード @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests acp::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 最後のエラーコードを書いた後の kome の失敗
///
/// # Errors
/// 測っていないコードページは扱わない使い方。
pub fn is_dbcs_lead_byte_ex(state: &mut dyn Conversions, (code_page, byte): (CodePageNumber, CharByte)) -> Result<Answer, Halt> {
    // 引数は BYTE で、上位のバイトは呼ぶ側の残りなので読まない。
    let [byte, ..] = byte.0.to_le_bytes();
    let lead = match page(named(state, code_page.0)?, state.code_page()).map_err(refused)? {
        Page::Cp932 => cp932::is_lead(byte),
        // 測った CPINFO の LeadByte の範囲 (0 と 0 の組で終わる)。
        Page::Measured(info) => in_lead_ranges(&info.lead_byte, byte),
        Page::Missing => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
    };
    Ok(Answer::new(if lead { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: 扱わない使い方は `Unsupported`
/// - 後: 実機の GetCPInfo と同じ値・最後のエラーコード・CPINFO @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests acp::the_default_host_matches_windows)
/// - 失敗: 変えうる state — CPINFO を書けなければ止める
///
/// # Errors
/// 測っていないコードページと、書けない CPINFO は扱わない使い方。
pub fn get_cp_info(state: &mut dyn Conversions, (code_page, info): (CodePageNumber, Va)) -> Result<Answer, Halt> {
    let found = match page(named(state, code_page.0)?, state.code_page()).map_err(refused)? {
        Page::Cp932 => &CP932_INFO,
        Page::Measured(info) => info,
        Page::Missing => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
    };
    let mut data = Vec::with_capacity(18);
    data.extend(found.max_char_size.to_le_bytes());
    data.extend(found.default_char);
    data.extend(found.lead_byte);
    input::write_out(&mut state.guest(), info.get(), &data)?;
    Ok(Answer::new(TRUE))
}
