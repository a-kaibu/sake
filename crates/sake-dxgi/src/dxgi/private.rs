//! オブジェクトに付けるデータ (SetPrivateData・GetPrivateData)。
//!
//! 実機 (guest/d3d11make.golden・d3d11swap.golden): データはオブジェクトに一つで、どの面から付けても同じ。
//! ゲストのオブジェクトも付けられる (guest/d3d11tags.golden): 付けると新しい物の AddRef、置き換えた古い物の Release の順に呼び、
//! 取り出すたびに AddRef を呼び、持ち主が消えると Release を呼ぶ。

use sake::win::series::{Method, methods};

use super::Dxgi;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::state;

/// 処理の関数の答え `reply` の前に、消えたオブジェクトに付いていたゲストのオブジェクトを手放す。
///
/// # 契約
/// - 拒む: 手放す物があるのに、値を返す答えでなければ内部の不変条件の違反
/// - 後: 手放す物が無ければ `reply`。あれば付いていた順に Release を呼び、答えの値を返す @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 手放す物の並びを取り出した後で止まる
pub(crate) fn settle(ctx: &mut Ctx<'_, '_, Dxgi>, reply: Reply) -> Result<Reply, End> {
    crate::d3d11::bind::discard_state(ctx)?;
    super::object::forget_shares(ctx)?;
    let farewells = core::mem::take(&mut ctx.dll_mut().farewells);
    if farewells.is_empty() {
        return Ok(reply);
    }
    let Reply::Return(value) = reply else {
        return Err(state("値を返さない関数がオブジェクトを消した"));
    };
    methods(ctx, farewells.into_iter().map(Method::release).collect(), value)
}
