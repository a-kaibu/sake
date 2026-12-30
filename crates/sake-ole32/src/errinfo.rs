//! スレッドのエラーの情報の表の行と、最後の CoUninitialize が情報を手放す所。処理と決まりは [`sake_ole32_core::errinfo`]。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::callback::Then;
use sake::win::ctx::Ctx;
use sake::win::ole32::Ole32;
use sake::win::ole32::errinfo::informed;
use sake::win::ole32::object::{Method, call};
use sake_ole32_core::errinfo::calls::{GetErrorInfo, SetErrorInfo};

/// ole32 の輸出するエラーの情報の関数 (oleaut32 の二つと同じ)。
pub static APIS: [Api; 2] = [
    api!(Ole32, "GetErrorInfo", narrow step(informed::<Ole32>) GetErrorInfo),
    api!(Ole32, "SetErrorInfo", narrow step(informed::<Ole32>) SetErrorInfo),
];

/// 手放した情報 `object` を Release し、`answer` を返す答え (最後の CoUninitialize)。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: Release を呼び、戻ったら `answer` @test(sake::guests errgive::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Reply, End>)]
pub(crate) fn release(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, answer: u32) -> Result<Reply, End> {
    call(ctx, object, Method::Release, Vec::new(), Then::Value(answer))
}

/// 呼んだスレッドのエラーの情報を手放し、Release を呼んでから 0 を返す答え (最後の CoUninitialize)。
///
/// # 契約
/// - 拒む: 関数の表を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 情報が無ければすぐに 0 @test(sake::guests errgive::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 情報を手放した後で止まる
pub(crate) fn let_go(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll_mut().errors.abandon(thread) {
        Some(object) => release(ctx, object, 0),
        None => Ok(Reply::Return(0)),
    }
}
