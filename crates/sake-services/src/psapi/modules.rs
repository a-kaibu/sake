//! 読み込まれているモジュールの一覧 (psapi の `EnumProcessModules`)。
//!
//! Windows 実機 (808、guest/procmods.golden) で測った: 入れ物が足りなくても TRUE で、要る大きさはいつも全ての分。入れ物には収まる
//! だけのハンドルを丸ごと書き、端数には触らない。成功は最後のエラーを変えない。NULL のプロセスは ERROR_INVALID_HANDLE。
//! 先頭は実行ファイル、ntdll、kernel32 で、残りの並びは実機でも走らせるたびに変わる。

use super::{Psapi, needs};
use sake_kernel32_core::modules::{Room, listing};
use sake::win::handles::Handle as KernelHandle;
use sake::win::ctx::Capacity;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::WordOut;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::psapi::cases::PsapiCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// モジュールの一覧の関数。
pub static APIS: [Api; 1] = [
    api!(Psapi, "EnumProcessModules", portable enum_process_modules),
];

/// GetCurrentProcess の疑似ハンドル。
const CURRENT_PROCESS: u32 = u32::MAX;

/// `EnumProcessModules(プロセス, 受け取り先, 大きさ, 要る大きさ)`。
///
/// # 契約
/// - 拒む: 自分の疑似ハンドルと NULL の他のプロセス、書けない受け取り先 (どちらも Windows で測っていない)、[`sake::win::Windows::module_bases`] の拒むもの
/// - 後: NULL は ERROR_INVALID_HANDLE で FALSE。他は収まるだけの基底と、全ての分の大きさを書いて TRUE @test(sake::guests procmods::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Psapi>, (KernelHandle, WordOut, Capacity, Va)) -> Result<Reply, End>)]
fn enum_process_modules(ctx: &mut Ctx<'_, '_, Psapi>, (process, out, size, needed): (KernelHandle, WordOut, Capacity, Va)) -> Result<Reply, End> {
    const API: &str = "EnumProcessModules";
    if process.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if process.0 != CURRENT_PROCESS {
        return Err(unsupported(API, PsapiCase::ModulesOfOtherHandle));
    }
    let bases = needs::module_bases(ctx, API)?;
    let many = u32::try_from(bases.len()).map_err(|_| sake::win::state("モジュールの数が 32 ビットを超える"))?;
    let listing = listing(Room(size.0), many, out.width());
    let kept = usize::try_from(listing.kept).map_err(|_| sake::win::state("モジュールの数"))?;
    let words: Vec<u32> = bases.into_iter().take(kept).collect();
    let bytes: Vec<u8> = words.into_iter().flat_map(|base| out.encoded(base).to_vec()).collect();
    abi::write_bytes(ctx.process(), ctx.env(), out.at(), &bytes).or_unsupported(API, PsapiCase::UnwritableModules)?;
    abi::write_u32(ctx.process(), ctx.env(), needed, listing.needed).or_unsupported(API, PsapiCase::UnwritableModules)?;
    Ok(Reply::Return(TRUE))
}
