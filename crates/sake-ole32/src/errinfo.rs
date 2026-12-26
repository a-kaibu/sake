//! スレッドのエラーの情報 (`SetErrorInfo`・`GetErrorInfo`)。Windows と同じく COM の側が持ち、oleaut32 の二つの関数はここを呼ぶ。
//!
//! 全て Windows 実機 (guest/errinfo.golden・guest/errgive.golden) で測った。情報はスレッドごとに一つ持つ。
//! - SetErrorInfo は、持っていた情報を Release してから、新しい情報を AddRef する。
//! - GetErrorInfo は、情報に IErrorInfo を QueryInterface で頼む。断られれば NULL を書いてその答えを返し、情報は持ったまま。受け取れば情報を
//!   Release して手放す。情報が無ければ NULL を書いて S_FALSE。
//! - 予約の引数が 0 でなければ E_INVALIDARG (GetErrorInfo は NULL を書く)。
//! - スレッドで初めて情報に触れた呼び出しは、最後のエラーを 0 にする。CoInitialize・OleInitialize を先に呼んでいれば変えない (guest/errtouch.golden)。
//! - 最後の CoUninitialize と、COM を初期化したまま終わるスレッドは、情報を Release して手放す。COM を初期化していないスレッドは、情報を
//!   Release しないまま終わる。

use sake::win::ole32::errinfo::Step;
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::Reserved;


use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api};
use sake::win::Reply;
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::Ole32;

use sake::win::ole32::object::{Method, call};

#[cfg(kani)]
mod proofs;

/// ole32 の輸出するエラーの情報の関数 (oleaut32 の二つと同じ)。
pub static APIS: [Api; 2] = [
    api!(Ole32, "GetErrorInfo", get_error_info),
    api!(Ole32, "SetErrorInfo", set_error_info),
];

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE。
const S_FALSE: u32 = 1;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// IID_IErrorInfo {1CF2B120-547D-101B-8E65-08002B2BD119}。
const IID_ERROR_INFO: [u8; 16] = [0x20, 0xB1, 0xF2, 0x1C, 0x7D, 0x54, 0x1B, 0x10, 0x8E, 0x65, 0x08, 0x00, 0x2B, 0x2B, 0xD1, 0x19];

/// 手放した情報 `object` を Release し、`answer` を返す答え (最後の CoUninitialize)。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: Release を呼び、戻ったら `answer` @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストの関数を呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Reply, End>)]
pub(crate) fn release(ctx: &mut Ctx<'_, '_, Ole32>, object: u32, answer: u32) -> Result<Reply, End> {
    call(ctx, object, Method::Release, Vec::new(), Then::Value(answer))
}

/// 呼んだスレッドのエラーの情報を手放し、Release を呼んでから 0 を返す答え (最後の CoUninitialize)。
///
/// # 契約
/// - 拒む: 関数の表を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 情報が無ければすぐに 0 @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 情報を手放した後で止まる
pub(crate) fn let_go(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll_mut().errors.abandon(thread) {
        Some(object) => release(ctx, object, 0),
        None => Ok(Reply::Return(0)),
    }
}

/// 呼んだスレッドが情報に触れたと覚える。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: スレッドの欄があり、COM の初期化も含めて初めてなら最後のエラーは 0 @test(sake::guests errtouch::the_default_host_matches_windows) @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を作った後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<(), End>)]
fn touch(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<(), End> {
    let thread = ctx.thread();
    if ctx.dll_mut().errors.touch(thread) { ctx.set_last_error(WinError::SUCCESS) } else { Ok(()) }
}

/// 新しい情報 `new` を AddRef する。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 無ければ S_OK、あれば AddRef を呼んで S_OK @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストの関数を呼ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32) -> Result<Reply, End>)]
fn keep(ctx: &mut Ctx<'_, '_, Ole32>, new: u32) -> Result<Reply, End> {
    if new == 0 { Ok(Reply::Return(S_OK)) } else { call(ctx, new, Method::Keep, Vec::new(), Then::Value(S_OK)) }
}

/// 番地 `out` へ NULL を書いて `answer` を返す。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書いて `answer` @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Reply, End>)]
fn nothing(ctx: &mut Ctx<'_, '_, Ole32>, out: u32, answer: u32) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(Va::new(out), &[0; 4])?, Reply::Return(answer)))
}

/// オブジェクトの関数が `result` を返した後の続き。
///
/// # 契約
/// - 拒む: [`target`] の拒むもの
/// - 後: 前の情報の Release の後は新しい情報の AddRef。QueryInterface が断れば NULL とその答え、受け取れば情報を Release して S_OK @test(sake::guests errinfo::the_default_host_matches_windows) @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 情報を手放した後で止まる
///
/// 篩型で絞らない: 答えはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Step, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Ole32>, step: Step, result: u32) -> Result<Reply, End> {
    match step {
        Step::Released { new } => keep(ctx, new),
        Step::Asked { out, .. } if result.cast_signed() < 0 => nothing(ctx, out, result),
        Step::Asked { object, .. } => {
            let thread = ctx.thread();
            let whole = ctx.dll_mut().errors.0.entry(thread).or_default().give(object);
            if whole { release(ctx, object, S_OK) } else { Ok(Reply::Return(S_OK)) }
        }
    }
}

/// `SetErrorInfo(予約, 情報)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 予約の引数が 0 でなければ E_INVALIDARG。他は持っていた情報を Release し、新しい情報を AddRef して持ち、S_OK @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持つ情報を入れ替えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Reserved, Va)) -> Result<Reply, End>)]
pub fn set_error_info(ctx: &mut Ctx<'_, '_, Ole32>, (reserved, new): (Reserved, Va)) -> Result<Reply, End> {
    if reserved.0 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    touch(ctx)?;
    let thread = ctx.thread();
    let old = ctx.dll_mut().errors.0.entry(thread).or_default().replace(new.get());
    if old == 0 { keep(ctx, new.get()) } else { call(ctx, old, Method::Release, Vec::new(), Then::ErrorInfo(Step::Released { new: new.get() })) }
}

/// `GetErrorInfo(予約, 情報の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 予約の引数が 0 でなければ NULL を書いて E_INVALIDARG。情報が無ければ NULL を書いて S_FALSE。あれば IErrorInfo を頼む ([`returned`]) @test(sake::guests errinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Reserved, Va)) -> Result<Reply, End>)]
pub fn get_error_info(ctx: &mut Ctx<'_, '_, Ole32>, (reserved, out): (Reserved, Va)) -> Result<Reply, End> {
    if reserved.0 != 0 {
        return nothing(ctx, out.get(), E_INVALIDARG);
    }
    touch(ctx)?;
    let thread = ctx.thread();
    let object = ctx.dll().errors.0.get(&thread).map(|slot| slot.held).absent(Absent::NotFound, 0);
    if object == 0 {
        return nothing(ctx, out.get(), S_FALSE);
    }
    let rest = vec![Arg::Block(IID_ERROR_INFO.to_vec()), Arg::Value(out.get())];
    call(ctx, object, Method::Query, rest, Then::ErrorInfo(Step::Asked { object, out: out.get() }))
}
