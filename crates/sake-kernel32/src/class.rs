//! プロセスの優先度の種類 (kernel32 の `SetPriorityClass`・`GetPriorityClass`)。
//!
//! sake のスレッドの進め方は種類で変わらないので、種類は覚えて答え、プロセスの一覧の写しに見せるだけ。
//!
//! 測った規則 (guest/procthr.golden の priority と background):
//! - 種類のビットを二つ以上渡せば、最も低い種類になる。種類のビットが一つでもあれば、知らないビットは見ない。
//! - 種類の確かめはハンドルの確かめより先。
//! - 背景の処理の始まりと終わりは、その旗だけを渡したときだけ。始めれば種類は NORMAL になる。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::PriorityNumber;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use crate::settings::{QUERY_ANY, SET_INFORMATION, own_process};
use sake::win::kernel32::class::{BACKGROUND_BEGIN, BACKGROUND_END, Class};

/// 優先度の種類の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetPriorityClass", get_priority_class),
    api!(Kernel32, "SetPriorityClass", set_priority_class),
];

/// `SetPriorityClass(プロセス, 種類)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: [`Settings::classify`] が受ければ TRUE で最後のエラーは変えない。種類でない値は (使えないハンドルでも) ERROR_INVALID_PARAMETER、使えないハンドルは [`own_process`] のエラー、背景の処理の状態に合わない旗はそのエラーで FALSE @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, PriorityNumber)) -> Result<Reply, End>)]
fn set_priority_class(ctx: &mut Ctx<'_, '_, Kernel32>, (process, asked): (Handle, PriorityNumber)) -> Result<Reply, End> {
    let elevated = ctx.core().start.elevated;
    if asked.0 != BACKGROUND_BEGIN && asked.0 != BACKGROUND_END && Class::of(asked.0).is_none() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if let Err(error) = own_process(ctx, "SetPriorityClass", process, SET_INFORMATION)? {
        return ctx.fail(error, FALSE);
    }
    match ctx.dll_mut().settings.classify(asked.0, elevated) {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// `GetPriorityClass(プロセス)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは `Unsupported`
/// - 後: 種類の値で、最後のエラーは変えない。使えないハンドルは [`own_process`] のエラーで 0 @test(sake::guests procthr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn get_priority_class(ctx: &mut Ctx<'_, '_, Kernel32>, (process,): (Handle,)) -> Result<Reply, End> {
    match own_process(ctx, "GetPriorityClass", process, QUERY_ANY)? {
        Ok(()) => Ok(Reply::Return(ctx.dll().settings.class.bit())),
        Err(error) => ctx.fail(error, 0),
    }
}
