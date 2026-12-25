//! スレッドのエラーの情報 (oleaut32 の `SetErrorInfo`・`GetErrorInfo`)。情報は ole32 が持つ。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::Reserved;
use sake::win::ctx::Ctx;
use crate::Oleaut32;

use super::needs;

/// エラーの情報の関数。
pub static APIS: [Api; 2] = [
    api!(Oleaut32, "GetErrorInfo", get_error_info),
    api!(Oleaut32, "SetErrorInfo", set_error_info),
];

/// `SetErrorInfo(予約, 情報)`。
///
/// # 契約
/// - 拒む: ole32 の拒むもの
/// - 後: ole32 の答え @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持つ情報を入れ替えた後で止まる
fn set_error_info(ctx: &mut Ctx<'_, '_, Oleaut32>, args: (Reserved, Va)) -> Result<Reply, End> {
    needs::set_error_info(ctx, args)
}

/// `GetErrorInfo(予約, 情報の出力先)`。
///
/// # 契約
/// - 拒む: ole32 の拒むもの
/// - 後: ole32 の答え @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_error_info(ctx: &mut Ctx<'_, '_, Oleaut32>, args: (Reserved, Va)) -> Result<Reply, End> {
    needs::get_error_info(ctx, args)
}
