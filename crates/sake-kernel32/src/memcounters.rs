//! プロセスのメモリの量 (kernel32 の `K32GetProcessMemoryInfo`、psapi の `GetProcessMemoryInfo`)。
//!
//! Windows 実機 (guest/procmem.golden) で測った: 長さが初めの版より短ければハンドルを見る前に ERROR_INSUFFICIENT_BUFFER、疑似ハンドルでも
//! QUERY_INFORMATION か QUERY_LIMITED_INFORMATION で開いたハンドルでもよく、プロセスでなければ ERROR_INVALID_HANDLE、
//! どちらの権利も無ければ ERROR_ACCESS_DENIED。量は機械で違うので、比べるのは確保して触る前後の大小。
//!
//! sake は確定したページを全て使っているものとし、作業セットは実体を対応づけた量 ([`kome::Kernel::mapped_bytes`])。
//! 最大と返した量は、ページを外す所 ([`Windows::note_returned`]) で覚える。

use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, abi};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::args::Capacity;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::handles::Handle as KernelHandle;
use sake::win::kernel32::Kernel32;

/// メモリの量の関数。
pub static APIS: [Api; 1] = [api!(Kernel32, "K32GetProcessMemoryInfo", k32_get_process_memory_info)];

/// `K32GetProcessMemoryInfo(プロセス, 受け取り先, 長さ)`。
///
/// # 契約
/// - 拒む: [`Windows::process_memory`] の拒むもの、書けない受け取り先
/// - 後: 量を書いて TRUE。失敗は最後のエラーを置いて FALSE @test(sake::guests procmem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (KernelHandle, Va, Capacity)) -> Result<Reply, End>)]
fn k32_get_process_memory_info(ctx: &mut Ctx<'_, '_, Kernel32>, (process, out, cb): (KernelHandle, Va, Capacity)) -> Result<Reply, End> {
    const API: &str = "K32GetProcessMemoryInfo";
    let (win, env) = ctx.whole();
    match win.process_memory(env, API, process, cb)? {
        Ok(counters) => {
            abi::write_bytes(ctx.process(), ctx.env(), out, &counters).or_unsupported(API, Kernel32Case::UnreadableWritableMemory)?;
            Ok(Reply::Return(TRUE))
        }
        Err(error) => ctx.fail(error, FALSE),
    }
}
