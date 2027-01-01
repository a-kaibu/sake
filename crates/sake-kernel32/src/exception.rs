//! 未処理の例外の関数 (kernel32 の `SetUnhandledExceptionFilter`・`UnhandledExceptionFilter`) と、ベクタ化されたハンドラの登録
//! (`AddVectoredExceptionHandler`・`AddVectoredContinueHandler` と取り外し。[`sake_kernel32_core::exception::vectored`])。
//!
//! 置いた関数を覚え、前の関数を返す (初めは NULL)。関数が置いてあるときに例外がどのハンドラにも
//! 処理されなければ、配送がその関数を呼んで続きを決める ([`crate::win::kernel32::seh`]、guest/modules.golden・
//! guest/seh.golden・guest/sehunhandled.golden)。

use sake::guest::Va;
use sake::win::api::{Api, api};
use sake::win::Reply;
use sake::win::callback::{Arg, Callback, Then};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::handlers::handlers;
use sake_kernel32_core::exception::calls::{add_vectored_continue_handler, add_vectored_exception_handler, remove_vectored_continue_handler, remove_vectored_exception_handler, set_unhandled_exception_filter};
use sake::win::kernel32::exception::EXECUTE_HANDLER;

/// 未処理の例外の関数とベクタ化されたハンドラ。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "SetUnhandledExceptionFilter", pure(handlers) set_unhandled_exception_filter),
    api!(Kernel32, "UnhandledExceptionFilter", unhandled_exception_filter),
    api!(Kernel32, "AddVectoredExceptionHandler", pure(handlers) add_vectored_exception_handler),
    api!(Kernel32, "RemoveVectoredExceptionHandler", pure(handlers) remove_vectored_exception_handler),
    api!(Kernel32, "AddVectoredContinueHandler", narrow pure(handlers) add_vectored_continue_handler),
    api!(Kernel32, "RemoveVectoredContinueHandler", narrow pure(handlers) remove_vectored_continue_handler),
];

/// 置いてある未処理の例外の関数を EXCEPTION_POINTERS で呼び、[`unhandled`] を答える (Windows 実機 guest/uef.golden)。
///
/// # 契約
/// - 後: 置いた関数があれば、その関数を `pointers` で呼んで [`unhandled`] の答え。無ければ EXCEPTION_EXECUTE_HANDLER。最後のエラーは変えない @test(sake::guests uef::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn unhandled_exception_filter(ctx: &mut Ctx<'_, '_, Kernel32>, (pointers,): (Va,)) -> Result<Reply, End> {
    let filter = ctx.dll().top_filter;
    if filter == 0 {
        return Ok(Reply::Return(EXECUTE_HANDLER));
    }
    Ok(Reply::Call(Callback { target: filter, args: vec![Arg::Value(pointers.get())], then: Then::Unhandled }))
}
