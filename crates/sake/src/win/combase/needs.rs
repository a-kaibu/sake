//! combase が他の DLL とプロセス全体に頼むこと。combase の処理の関数がプロセスの核の外へ手を伸ばすのは、ここの関数を
//! 通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::ole32::coinit::{self, Apartment};

use super::Combase;

/// 呼んだスレッドが COM を初期化しているか (ole32 の CoInitialize と同じ回数)。
///
/// # 契約
/// - 後: 回数が 0 でなければ真 @test(sake::guests winrtinit::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn initialized(ctx: &Ctx<'_, '_, Combase>) -> bool {
    ctx.view().ole32.co_init.initialized(ctx.thread())
}

/// 呼んだスレッドを種類 `wanted` のアパートメントで初期化する (ole32 の CoInitializeEx と同じ回数と種類)。
///
/// # 契約
/// - 拒む: 回数が尽きれば `api` の `Unsupported`
/// - 後: [`coinit::initialize`] の答え @test(sake::guests winrtinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`coinit::initialize`] の失敗
///
/// 篩型で絞らない: 答えは HRESULT (ゲストへ返す語)
#[flux_rs::sig(fn(&mut Ctx<Combase>, &str, Apartment) -> Result<u32, End>)]
pub(super) fn initialize(ctx: &mut Ctx<'_, '_, Combase>, api: &'static str, wanted: Apartment) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    coinit::initialize(&mut Ctx::new(win, env, at), api, wanted)
}

/// 呼んだスレッドの COM の初期化の回数を一つ減らす (ole32 の CoUninitialize と同じ)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`coinit::uninitialize`] のとおり @test(sake::guests winrtinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`coinit::uninitialize`] の失敗
pub(super) fn uninitialize(ctx: &mut Ctx<'_, '_, Combase>) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    coinit::uninitialize(&mut Ctx::new(win, env, at))
}
