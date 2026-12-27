//! 可変長引数の行。32 ビットの呼び出しは引数をスタックから読み、x64 の呼び出しは列の番地を受け取る。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::portable::VaList;

use super::write;
use crate::{Encoding, User};

/// 名前 `$name` の可変長引数の関数の行。32 ビットは `$narrow`、x64 は `$wide` を呼ぶ。
macro_rules! variadic_row {
    ($name:literal, $narrow:path, $wide:path) => {
        ::sake::win::api::Api {
            args: 0,
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                crate::saw(loans, win, crate::frame::FirstUse::CALLED)?;
                if call.is_slots() {
                    ::sake::win::portable::dispatch($wide, loans, (win, env), call)
                } else {
                    ::sake::win::ctx::dispatch($narrow, loans, (win, env), call)
                }
            }),
            ..row!(User32, $name, portable $wide, crate::frame::FirstUse::CALLED)
        }
    };
}
pub(super) use variadic_row;

/// 32 ビットの `wsprintf(出力, 書式, ...)` の A 版と W 版。引数はスタックの戻り先の後ろから読む (呼び出し元が捨てる)。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] と同じ @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests wsprintfw::the_default_host_matches_windows)
fn wsprintf(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding) -> Result<Reply, End> {
    let [buffer, format] = match ctx.stacked()? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    write(ctx, (encoding.pick("wsprintfA", "wsprintfW"), encoding), (Va::new(buffer), Va::new(format), ctx.stack_args()?.wrapping_add(8)))
}

/// # 契約
/// - 拒む: [`wsprintf`] の拒む書式なら `End`
/// - 後: A 版の [`wsprintf`] @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`wsprintf`] と同じ
pub(super) fn stacked_a(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    wsprintf(ctx, Encoding::Ansi)
}

/// # 契約
/// - 拒む: [`wsprintf`] の拒む書式なら `End`
/// - 後: W 版の [`wsprintf`] @test(sake::guests wsprintfw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`wsprintf`] と同じ
pub(super) fn stacked_w(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    wsprintf(ctx, Encoding::Wide)
}

/// x64 の `wsprintfA`。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] と同じ @test(sake::guests x64wsprintf::the_default_host_matches_windows)
pub(super) fn wsprintf_a(ctx: &mut Ctx<'_, '_, User>, (buffer, format, arguments): (Va, Va, VaList)) -> Result<Reply, End> {
    write(ctx, ("wsprintfA", Encoding::Ansi), (buffer, format, arguments.0))
}

/// x64 の `wsprintfW`。
///
/// # 契約
/// - 拒む: [`write`] の拒むもの
/// - 後: [`write`] と同じ @test(sake::guests x64wsprintf::the_default_host_matches_windows)
pub(super) fn wsprintf_w(ctx: &mut Ctx<'_, '_, User>, (buffer, format, arguments): (Va, Va, VaList)) -> Result<Reply, End> {
    write(ctx, ("wsprintfW", Encoding::Wide), (buffer, format, arguments.0))
}
