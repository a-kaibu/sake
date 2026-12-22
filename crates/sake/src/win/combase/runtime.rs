//! Windows Runtime の初期化 (combase の `RoInitialize`・`RoUninitialize`)。
//!
//! 全て Windows 実機 (guest/winrtinit.golden) で測った。COM の初期化 (ole32 の CoInitializeEx) と同じ回数と
//! アパートメントの種類を使い、互いに重ねられる: RoInitialize の後の CoInitializeEx は S_FALSE か RPC_E_CHANGED_MODE で、
//! RoUninitialize と CoUninitialize はどちらでも同じ回数を減らす。種類は RO_INIT_SINGLETHREADED (0) と
//! RO_INIT_MULTITHREADED (1) で、他は初期化していないスレッドで E_INVALIDARG (最後のエラーは 0)。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::CombaseCase;
use crate::win::combase::{Combase, needs};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::coinit::{Apartment, E_INVALIDARG};

/// Windows Runtime の初期化の関数。
pub static APIS: [Api; 2] = [
    api!(Combase, "RoInitialize", ro_initialize),
    api!(Combase, "RoUninitialize", ro_uninitialize),
];

/// RO_INIT_TYPE の `kind` の、アパートメントの種類。
///
/// # 契約
/// - 拒む: RO_INIT_SINGLETHREADED と RO_INIT_MULTITHREADED の他は None
/// - 後: 0 は一本、1 は複数 @kani(runtime_kinds)
///
/// 篩型で絞らない: 種類はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> Option<Apartment>)]
const fn apartment_of(kind: u32) -> Option<Apartment> {
    match kind {
        0 => Some(Apartment::Single),
        1 => Some(Apartment::Multi),
        _ => None,
    }
}

/// # 契約
/// - 拒む: 初期化してあるスレッドへの他の種類 (測っていない)、回数が尽きれば `End`
/// - 後: 他の種類は E_INVALIDARG と最後のエラー 0。一本か複数なら CoInitializeEx と同じ (初めては S_OK と最後のエラー 0、同じ種類は S_FALSE、違う種類は RPC_E_CHANGED_MODE) @test(sake::guests winrtinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を足した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 種類はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Combase>, (u32,)) -> Result<Reply, End>)]
fn ro_initialize(ctx: &mut Ctx<'_, '_, Combase>, (kind,): (u32,)) -> Result<Reply, End> {
    const API: &str = "RoInitialize";
    let Some(wanted) = apartment_of(kind) else {
        if needs::initialized(ctx) {
            return Err(unsupported(API, CombaseCase::BadKindOnInitializedThread));
        }
        return ctx.fail(WinError::SUCCESS, E_INVALIDARG);
    };
    needs::initialize(ctx, API, wanted).map(Reply::Return)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: CoUninitialize と同じ (最後の一回は最後のエラーを ERROR_MOD_NOT_FOUND にし、初期化していないスレッドは何もしない) @test(sake::guests winrtinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を減らした後で最後のエラーを書く途中で止まる
fn ro_uninitialize(ctx: &mut Ctx<'_, '_, Combase>, (): ()) -> Result<Reply, End> {
    needs::uninitialize(ctx)?;
    Ok(Reply::Return(0))
}

#[cfg(kani)]
mod proofs;
