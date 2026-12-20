//! 未処理の例外の関数 (kernel32 の `SetUnhandledExceptionFilter`)。
//!
//! 置いた関数を覚え、前の関数を返す (初めは NULL)。関数が置いてあるときに例外がどのハンドラにも
//! 処理されなければ、配送がその関数を呼んで続きを決める ([`crate::win::kernel32::seh`]、guest/modules.golden・
//! guest/seh.golden・guest/sehunhandled.golden)。

use crate::win::api::{Api, api};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 未処理の例外の関数。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "SetUnhandledExceptionFilter", set_unhandled_exception_filter),
];

/// 関数を置き、前の関数を返す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 前に置いた関数 (初めは NULL) を返し、`filter` を覚える。最後のエラーは変えない @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_unhandled_exception_filter(ctx: &mut Ctx<'_, '_, Kernel32>, (filter,): (u32,)) -> Result<Reply, End> {
    let previous = core::mem::replace(&mut ctx.dll_mut().top_filter, filter);
    Ok(Reply::Return(previous))
}
