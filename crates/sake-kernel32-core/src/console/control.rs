//! コンソールの制御の知らせ (kernel32 の `SetConsoleCtrlHandler`)。
//!
//! 登録した関数の並びと、Ctrl+C を無視する印をプロセスが持つ。同じ関数を重ねて登録でき、外すときは
//! 後から登録したものを一つ外す。登録していない関数は外せない (ERROR_INVALID_PARAMETER)。sake は
//! コンソールの出来事 (Ctrl+C・Ctrl+Break・閉じること) を起こさないので、登録した関数は呼ばれない
//! (guest/signal.golden)。
//!
//! コンソールのサブシステムのプログラムはコンソールを持ち、入力と出力のコードページは地域の設定の OEM コードページで
//! 始まる (guest/concode.golden)。親がコンソールを持てば、子は同じコンソールを使うので、変えたコードページは互いに見える
//! (guest/conshare.golden)。GUI のプログラムはコンソールを持たず、コードページを聞くと 0 (guest/nocon.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{Bool32, CodePageNumber};
use sake_winapi::error::WinError;
use sake_winapi::portable::CodeAt;
use sake_winapi::step::{Answer, Halt};

use super::{Console, ConsolePages, Handler, Side};
use crate::cases::Kernel32Case;
use crate::codepage::valid::measured_validity;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// コンソールの制御の関数の触る所。
pub trait Attached {
    /// 呼んだプロセスの登録した関数と印。
    fn console(&mut self) -> &mut Console;
    /// 呼んだプロセスのコンソールのコードページ (コンソールを持たなければ `None`)。
    fn pages(&mut self) -> Option<&mut ConsolePages>;
    /// 既定の OEM コードページ。
    fn oem(&self) -> u32;
}

/// `IsValidCodePage` の測った番号の他の、コンソールが使えないと測った番号 (guest/conpages.golden)。
const REFUSED_PAGES: [u32; 5] = [42, 12000, 99999, 0x101F4, u32::MAX];

/// コンソールがコードページ `page` を使えるか。
///
/// # 契約
/// - 拒む: Windows で測っていない番号なら `None`
/// - 後: `IsValidCodePage` の測った答えと同じで、[`REFUSED_PAGES`] は偽 @kani(console_page_validity) @test(sake::guests conpages::the_default_host_matches_windows)
fn usable(page: u32) -> Option<bool> {
    if REFUSED_PAGES.contains(&page) { Some(false) } else { measured_validity(page) }
}

/// 関数を登録するか外す。関数が NULL なら、Ctrl+C を無視する印を立てるか下ろす。
///
/// # 契約
/// - 拒む: なし
/// - 後: NULL なら印を `add` にして TRUE。登録は TRUE。登録していない関数を外せば FALSE と ERROR_INVALID_PARAMETER。成功は最後のエラーを変えない @test(sake::guests signal::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn set_console_ctrl_handler(state: &mut dyn Attached, (handler, add): (CodeAt, Bool32)) -> Result<Answer, Halt> {
    let handler = handler.at();
    let add = add.0 != 0;
    if handler.get() == 0 {
        state.console().ignore_ctrl_c(add);
        return Ok(Answer::new(TRUE));
    }
    if state.console().set(Handler(handler.get()), add) {
        return Ok(Answer::new(TRUE));
    }
    Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE))
}

/// コンソールの `side` のコードページを返す。
///
/// # 契約
/// - 拒む: なし
/// - 後: コンソールがあればコードページ (最後のエラーは変えない)。無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
fn answer_page(state: &mut dyn Attached, side: Side) -> Result<Answer, Halt> {
    Ok(match state.pages() {
        Some(pages) => Answer::new(pages.page(side)),
        None => Answer::fail(WinError::INVALID_HANDLE, 0),
    })
}

/// `SetConsoleOutputCP` の成功が残す最後のエラー (ERROR_SEM_NOT_FOUND、guest/conpages.golden)。
const OUTPUT_LEAVES: WinError = WinError::SEM_NOT_FOUND;

/// コンソールの `side` のコードページを変える返事。
///
/// # 契約
/// - 拒む: コンソールがあって、使えるかを測っていない番号
/// - 後: コンソールが無ければ番号に依らず ERROR_INVALID_HANDLE、使えない番号は ERROR_INVALID_PARAMETER で、どちらも FALSE で何も変えない。他は `side` だけを `page` にして TRUE で、入力は最後のエラーを変えず、出力は [`OUTPUT_LEAVES`] にする @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
fn set_page(state: &mut dyn Attached, side: Side, page: u32) -> Result<Answer, Halt> {
    let Some(pages) = state.pages() else { return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) };
    match usable(page) {
        None => return Err(Halt::Refused(Kernel32Case::UnmeasuredCodePage.into())),
        Some(false) => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        Some(true) => pages.set(side, page),
    }
    Ok(match side {
        Side::Input => Answer::new(TRUE),
        Side::Output => Answer::fail(OUTPUT_LEAVES, TRUE),
    })
}

/// コンソールの入力のコードページを変える。
///
/// # 契約
/// - 拒む: [`set_page`] の拒むもの
/// - 後: 入力の [`set_page`] の返事 @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
///
/// # Errors
/// 測っていないコードページ。
pub fn set_console_cp(state: &mut dyn Attached, (page,): (CodePageNumber,)) -> Result<Answer, Halt> {
    set_page(state, Side::Input, page.0)
}

/// コンソールの出力のコードページを変える。
///
/// # 契約
/// - 拒む: [`set_page`] の拒むもの
/// - 後: 出力の [`set_page`] の返事 @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
///
/// # Errors
/// 測っていないコードページ。
pub fn set_console_output_cp(state: &mut dyn Attached, (page,): (CodePageNumber,)) -> Result<Answer, Halt> {
    set_page(state, Side::Output, page.0)
}

/// コンソールの入力のコードページ。
///
/// # 契約
/// - 拒む: なし
/// - 後: コンソールがあれば入力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn get_console_cp(state: &mut dyn Attached, (): ()) -> Result<Answer, Halt> {
    answer_page(state, Side::Input)
}

/// コンソールの出力のコードページ。
///
/// # 契約
/// - 拒む: なし
/// - 後: コンソールがあれば出力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn get_console_output_cp(state: &mut dyn Attached, (): ()) -> Result<Answer, Halt> {
    answer_page(state, Side::Output)
}

/// 既定の OEM コードページ。
///
/// # 契約
/// - 後: 実行の設定の地域の OEM コードページ (932 か 437) @test(sake::guests concode::the_default_host_matches_windows)
///
/// # Errors
/// 止まらない。
pub fn get_oem_cp(state: &mut dyn Attached, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(state.oem()))
}
