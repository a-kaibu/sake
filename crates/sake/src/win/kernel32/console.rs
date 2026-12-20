//! コンソールの制御の知らせ (kernel32 の `SetConsoleCtrlHandler`)。
//!
//! 登録した関数の並びと、Ctrl+C を無視する印をプロセスが持つ。同じ関数を重ねて登録でき、外すときは
//! 後から登録したものを一つ外す。登録していない関数は外せない (ERROR_INVALID_PARAMETER)。sake は
//! コンソールの出来事 (Ctrl+C・Ctrl+Break・閉じること) を起こさないので、登録した関数は呼ばれない
//! (guest/signal.golden)。

use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// コンソールの制御の関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "SetConsoleCtrlHandler", set_console_ctrl_handler),
];

/// プロセスのコンソールの制御の知らせの状態。
#[derive(Debug, Default)]
pub(in crate::win) struct Console {
    /// 登録した関数 (登録の順)。
    handlers: Vec<Va>,
    /// `SetConsoleCtrlHandler(NULL, TRUE)` で立てた、Ctrl+C を無視する印。
    ignore_ctrl_c: bool,
}

impl Console {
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
