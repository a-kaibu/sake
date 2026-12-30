//! psapi の `GetProcessMemoryInfo`。量の決め方は kernel32 の `K32GetProcessMemoryInfo` と同じ ([`sake::win::Windows::process_memory`])。

use super::{Psapi, needs};
use sake::end::End;
use sake::win::portable::MemoryCountersOut;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::ctx::{Capacity, Ctx};
use sake::win::handles::Handle as KernelHandle;
use crate::psapi::cases::PsapiCase;

/// メモリの量の関数。
pub static APIS: [Api; 1] = [api!(Psapi, "GetProcessMemoryInfo", portable get_process_memory_info)];

/// `GetProcessMemoryInfo(プロセス, 受け取り先, 長さ)`。
///
/// # 契約
/// - 拒む: [`sake::win::Windows::process_memory`] の拒むもの、書けない受け取り先
/// - 後: 量を書いて TRUE。失敗は最後のエラーを置いて FALSE @test(sake::guests procmem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Psapi>, (KernelHandle, MemoryCountersOut, Capacity)) -> Result<Reply, End>)]
fn get_process_memory_info(ctx: &mut Ctx<'_, '_, Psapi>, (process, out, cb): (KernelHandle, MemoryCountersOut, Capacity)) -> Result<Reply, End> {
    const API: &str = "GetProcessMemoryInfo";
    match needs::process_memory(ctx, API, process, cb)? {
        Ok(counters) => {
            abi::write_bytes(ctx.process(), ctx.env(), out.at(), &counters).or_unsupported(API, PsapiCase::UnwritableMemoryCounters)?;
            Ok(Reply::Return(TRUE))
        }
        Err(error) => ctx.fail(error, FALSE),
    }
}
