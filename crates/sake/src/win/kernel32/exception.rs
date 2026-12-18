//! 未処理の例外の関数 (kernel32 の `SetUnhandledExceptionFilter`)。
//!
//! 置いた関数を覚え、前の関数を返す (初めは NULL)。関数が置いてあるときに例外がどのハンドラにも
//! 処理されなければ、配送がその関数を呼んで続きを決める ([`crate::win::kernel32::seh`]、guest/modules.golden・
//! guest/seh.golden・guest/sehunhandled.golden)。

use crate::win::api::{Api, At, api};
use crate::win::{Env, Reply, Windows};
use crate::end::End;

/// 未処理の例外の関数。
pub static APIS: [Api; 1] = [
    api!("kernel32", "SetUnhandledExceptionFilter", set_unhandled_exception_filter),
];

/// 関数を置き、前の関数を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 前に置いた関数 (初めは NULL) を返し、`filter` を覚える。最後のエラーは変えない @test(sake::modules modules::the_default_host_matches_windows)
/// - 変える: win
/// - 失敗: 何も変えない
fn set_unhandled_exception_filter(win: &mut Windows, _: &mut Env<'_>, _: At, [filter]: [u32; 1]) -> Result<Reply, End> {
    let previous = core::mem::replace(&mut win.kernel32.top_filter, filter);
    Ok(Reply::Return(previous))
}
