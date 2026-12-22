//! コンソールの制御の知らせ (kernel32 の `SetConsoleCtrlHandler`)。
//!
//! 登録した関数の並びと、Ctrl+C を無視する印をプロセスが持つ。同じ関数を重ねて登録でき、外すときは
//! 後から登録したものを一つ外す。登録していない関数は外せない (ERROR_INVALID_PARAMETER)。sake は
//! コンソールの出来事 (Ctrl+C・Ctrl+Break・閉じること) を起こさないので、登録した関数は呼ばれない
//! (guest/signal.golden)。
//!
//! コンソールのサブシステムのプログラムはコンソールを持ち、入力と出力のコードページは地域の設定の OEM コードページで
//! 始まる (guest/concode.golden)。GUI のプログラムはコンソールを持たず、コードページを聞くと 0 (guest/nocon.golden)。

use crate::run::CodePage;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// コンソールの制御の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "SetConsoleCtrlHandler", set_console_ctrl_handler),
    api!(Kernel32, "GetConsoleCP", get_console_cp),
    api!(Kernel32, "GetConsoleOutputCP", get_console_output_cp),
    api!(Kernel32, "GetOEMCP", get_oem_cp),
];

/// プロセスのコンソールの制御の知らせの状態。
#[derive(Debug, Default)]
pub(in crate::win) struct Console {
    /// 登録した関数 (登録の順)。
    handlers: Vec<Va>,
    /// `SetConsoleCtrlHandler(NULL, TRUE)` で立てた、Ctrl+C を無視する印。
    ignore_ctrl_c: bool,
    /// プロセスにコンソールが付いているか。
    attached: bool,
}

/// `IMAGE_SUBSYSTEM_WINDOWS_CUI`。
const CONSOLE_SUBSYSTEM: u16 = 3;

impl Console {
    /// サブシステム `subsystem` の実行ファイルのプロセスを始める。コンソールのサブシステムならコンソールを付ける。
    ///
    /// # 契約
    /// - 後: コンソールのサブシステム (3) のときだけ、コンソールが付いている @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows) @kani(console_pages)
    /// - 変える: self
    ///
    /// 篩型で絞らない: サブシステムはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub(in crate::win) const fn begin(&mut self, subsystem: u16) {
        self.attached = subsystem == CONSOLE_SUBSYSTEM;
    }

    /// コンソールの入力と出力のコードページ。コンソールが無ければ None。
    ///
    /// # 契約
    /// - 拒む: コンソールが無ければ None
    /// - 後: `code_page` の OEM コードページ @kani(console_pages)
    ///
    /// 篩型で絞らない: 欄を返すだけ
    #[flux_rs::spec(fn(&Self, CodePage) -> Option<u32>)]
    const fn code_page(&self, code_page: CodePage) -> Option<u32> {
        if self.attached { Some(code_page.oem()) } else { None }
    }

    /// 関数を登録するか外す。外せたか (登録はいつも成功)。
    ///
    /// # 契約
    /// - 後: `add` なら `handler` を並びの最後に足して true。外すなら、並びの最後から探した同じ関数を一つ除いて true、無ければ並びを変えずに false @test(sake::guests signal::the_default_host_matches_windows)
    /// - 変える: self
    fn set(&mut self, handler: Va, add: bool) -> bool {
        if add {
            self.handlers.push(handler);
            return true;
        }
        match self.handlers.iter().rposition(|&registered| registered == handler) {
            Some(index) => {
                self.handlers.remove(index);
                true
            }
            None => false,
        }
    }
}

/// 関数を登録するか外す。関数が NULL なら、Ctrl+C を無視する印を立てるか下ろす。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: NULL なら印を `add` にして TRUE。登録は TRUE。登録していない関数を外せば FALSE と ERROR_INVALID_PARAMETER。成功は最後のエラーを変えない @test(sake::guests signal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn set_console_ctrl_handler(ctx: &mut Ctx<'_, '_, Kernel32>, (handler, add): (u32, u32)) -> Result<Reply, End> {
    let add = add != 0;
    if handler == 0 {
        ctx.dll_mut().console.ignore_ctrl_c = add;
        return Ok(Reply::Return(TRUE));
    }
    if ctx.dll_mut().console.set(Va::new(handler), add) {
        return Ok(Reply::Return(TRUE));
    }
    ctx.fail(WinError::INVALID_PARAMETER, FALSE)
}

/// コンソールのコードページを返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあればコードページ (最後のエラーは変えない)。無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<Reply, End>)]
fn answer_page(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Reply, End> {
    let code_page = ctx.core().code_page;
    match ctx.dll().console.code_page(code_page) {
        Some(page) => Ok(Reply::Return(page)),
        None => ctx.fail(WinError::INVALID_HANDLE, 0),
    }
}

/// コンソールの入力のコードページ。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあれば入力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_console_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    answer_page(ctx)
}

/// コンソールの出力のコードページ。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあれば出力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_console_output_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    answer_page(ctx)
}

/// 既定の OEM コードページ。
///
/// # 契約
/// - 拒む: なし
/// - 後: 実行の設定の地域の OEM コードページ (932 か 437) @test(sake::guests concode::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn get_oem_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.core().code_page.oem()))
}

#[cfg(kani)]
mod proofs;
