//! 読み込まれているモジュールの一覧 (psapi の `EnumProcessModules`)。
//!
//! Windows 実機 (808、guest/procmods.golden) で測った: 入れ物が足りなくても TRUE で、要る大きさはいつも全ての分。入れ物には収まる
//! だけのハンドルを丸ごと書き、端数には触らない。成功は最後のエラーを変えない。NULL のプロセスは ERROR_INVALID_HANDLE。
//! 先頭は実行ファイル、ntdll、kernel32 で、残りの並びは実機でも走らせるたびに変わる。

use super::{Psapi, needs};
use crate::win::handles::Handle as KernelHandle;
use crate::win::ctx::Capacity;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::PsapiCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// モジュールの一覧の関数。
pub static APIS: [Api; 1] = [
    api!(Psapi, "EnumProcessModules", typed enum_process_modules),
];

/// GetCurrentProcess の疑似ハンドル。
const CURRENT_PROCESS: u32 = u32::MAX;

/// `size` バイトの入れ物に丸ごと収まる、`many` 個のハンドルの数。
///
/// # 契約
/// - 後: 4 バイトずつ収まる数と `many` の小さい方 @kani(psapi_module_room)
#[flux_rs::sig(fn(u32, u32[@many]) -> u32{room: room <= many})]
const fn room(size: u32, many: u32) -> u32 {
    let whole = size / 4;
    if whole < many { whole } else { many }
}

/// `EnumProcessModules(プロセス, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 拒む: 自分の疑似ハンドルと NULL の他のプロセス、書けない受け取り先 (どちらも Windows で測っていない)、[`crate::win::Windows::module_bases`] の拒むもの
/// - 後: NULL は ERROR_INVALID_HANDLE で FALSE。他は収まるだけの基底と、全ての分の大きさを書いて TRUE @test(sake::guests procmods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Psapi>, (KernelHandle, Va, Capacity, Va)) -> Result<Reply, End>)]
fn enum_process_modules(ctx: &mut Ctx<'_, '_, Psapi>, (process, out, size, needed): (KernelHandle, Va, Capacity, Va)) -> Result<Reply, End> {
    const API: &str = "EnumProcessModules";
    if process.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if process.0 != CURRENT_PROCESS {
        return Err(unsupported(API, PsapiCase::ModulesOfOtherHandle));
    }
    let bases = needs::module_bases(ctx, API)?;
    let many = u32::try_from(bases.len()).map_err(|_| crate::win::state("モジュールの数が 32 ビットを超える"))?;
    let kept = usize::try_from(room(size.0, many)).map_err(|_| crate::win::state("モジュールの数"))?;
    let words: Vec<u32> = bases.into_iter().take(kept).collect();
    abi::write_bytes(ctx.process(), ctx.env(), out, &crate::guest::le_bytes(&words)).or_unsupported(API, PsapiCase::UnwritableModules)?;
    abi::write_u32(ctx.process(), ctx.env(), needed, many.saturating_mul(4)).or_unsupported(API, PsapiCase::UnwritableModules)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
