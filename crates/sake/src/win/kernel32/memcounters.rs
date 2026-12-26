//! プロセスのメモリの量 (kernel32 の `K32GetProcessMemoryInfo`、psapi の `GetProcessMemoryInfo`)。
//!
//! Windows 実機 (guest/procmem.golden) で測った: 長さが初めの版より短ければハンドルを見る前に ERROR_INSUFFICIENT_BUFFER、疑似ハンドルでも
//! QUERY_INFORMATION か QUERY_LIMITED_INFORMATION で開いたハンドルでもよく、プロセスでなければ ERROR_INVALID_HANDLE、
//! どちらの権利も無ければ ERROR_ACCESS_DENIED。量は機械で違うので、比べるのは確保して触る前後の大小。
//!
//! sake は確定したページを全て使っているものとし、作業セットは実体を対応づけた量 ([`kome::Kernel::mapped_bytes`])。
//! 最大と返した量は、ページを外す所 ([`Windows::note_returned`]) で覚える。

use sake_kernel32_core::memory::counters::{Counters, Width, bytes, versions};
use sake_num::Clamped as _;
use sake_save::Save;

use crate::end::End;
use crate::guest::{PAGE, Va};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, CURRENT_PROCESS, FALSE, TRUE, api, unsupported};
use crate::win::args::Capacity;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle as KernelHandle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::word::Word;
use crate::win::{Env, Reply, Windows};

/// メモリの量の関数。
pub static APIS: [Api; 1] = [api!(Kernel32, "K32GetProcessMemoryInfo", k32_get_process_memory_info)];

/// PROCESS_QUERY_INFORMATION と PROCESS_QUERY_LIMITED_INFORMATION。
const QUERY: u32 = 0x1400;
/// ERROR_INSUFFICIENT_BUFFER
const INSUFFICIENT: WinError = WinError::code::<122>();

/// 使ったメモリの、今からは分からない量。
#[derive(Debug, Default, Clone, Copy, Save)]
pub(in crate::win) struct Usage {
    /// 外す前の作業セットの最大。
    #[save(1)]
    peak: u64,
    /// 外して返した量の和。
    #[save(2)]
    returned: u64,
}

impl Windows {
    /// プロセスが実体を対応づけている量。
    ///
    /// # 契約
    /// - 拒む: kome の失敗は `End`
    /// - 後: 対応づけているバイト数 @test(sake::guests procmem::the_default_host_matches_windows)
    pub(in crate::win) fn mapped_bytes(&self, env: &Env<'_>) -> Result<u64, End> {
        Ok(env.kernel.mapped_bytes(self.core.process)?)
    }

    /// ページを外した後で、外す前の量 `before` を覚える。
    ///
    /// # 契約
    /// - 前: `before` は外す直前の [`Windows::mapped_bytes`] @caller
    /// - 拒む: kome の失敗は `End`
    /// - 後: 最大を `before` 以上にし、減った量を返した量に足す @test(sake::guests procmem::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win) fn note_returned(&mut self, env: &Env<'_>, before: u64) -> Result<(), End> {
        let after = self.mapped_bytes(env)?;
        let usage = &mut self.own.kernel32.usage;
        usage.peak = usage.peak.max(before);
        usage.returned = usage.returned.saturating_add(before.saturating_sub(after));
        Ok(())
    }

    /// ハンドル `handle` のプロセスの、`cb` バイトの入れ物に書くメモリの量。
    ///
    /// # 契約
    /// - 拒む: 子のプロセスのハンドル (短くない入れ物のとき) は `End`
    /// - 後: 短ければ ERROR_INSUFFICIENT_BUFFER、プロセスでなければ ERROR_INVALID_HANDLE、問い合わせの権利が
    ///   無ければ ERROR_ACCESS_DENIED、他は書くバイト列 @test(sake::guests procmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
    pub fn process_memory(&self, env: &Env<'_>, api: &'static str, handle: KernelHandle, cb: Capacity) -> Result<Result<Vec<u8>, WinError>, End> {
        let width = match self.word() {
            Word::Narrow => Width::Four,
            Word::Wide => Width::Eight,
        };
        let [smallest, ..] = versions(width);
        if usize::try_from(cb.0).is_ok_and(|cb| cb < smallest) {
            return Ok(Err(INSUFFICIENT));
        }
        let access = if handle.0 == CURRENT_PROCESS {
            u32::MAX
        } else {
            match self.core.handles.get(handle) {
                Some(Object::Process(access)) => access,
                Some(Object::ChildProcess(_)) => return Err(unsupported(api, Kernel32Case::ChildProcessSettings)),
                _ => return Ok(Err(WinError::INVALID_HANDLE)),
            }
        };
        if access & QUERY == 0 {
            return Ok(Err(WinError::ACCESS_DENIED));
        }
        let current = self.mapped_bytes(env)?;
        let usage = self.own.kernel32.usage;
        let faults = u32::clamped(current.saturating_add(usage.returned).div_euclid(u64::from(PAGE)));
        let counters = Counters { faults, working: current, peak_working: usage.peak.max(current) };
        Ok(bytes(counters, width, cb.0).ok_or(INSUFFICIENT))
    }
}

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
