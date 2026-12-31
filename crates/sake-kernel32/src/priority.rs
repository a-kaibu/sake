//! スレッドの進め方 (kernel32 の `GetCurrentThread`・`SetThreadPriority`・`GetThreadPriority`・`Sleep`・`SleepEx`・`ResumeThread`・`SwitchToThread`)。
//!
//! SDL 1.2 の音のスレッドは、始めに自分の優先度を THREAD_PRIORITY_HIGHEST にする
//! (guest/semaphore.golden)。sake のスレッドの進め方は優先度で変わらないので、優先度は
//! 覚えて GetThreadPriority に答えるだけ (終わったスレッドもハンドルが残る間は置けて読める。guest/waitmany.golden)。
//! `Sleep` は何も待たない期限つきの待機で、期限まで呼んだスレッドを止める (SDL_Delay)。

use sake_kernel32_core::thread::access::{self, Asking};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::roster::{roster, running};
use sake::win::step::ended;
use sake_kernel32_core::thread::calls::running::{self, get_current_thread, resume_thread, switch_to_thread};
pub use sake_kernel32_core::thread::calls::running::{Aimed, SUSPEND_RESUME};
use sake_kernel32_core::thread::calls::placing::{get_thread_priority, set_thread_priority};
pub use sake_kernel32_core::thread::access::{QUERY_ANY, SET_ANY};
use sake::win::api::{Api, api, unsupported};
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::needs::id_of;

/// スレッドの疑似ハンドルと優先度の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "ResumeThread", pure(running) resume_thread),
    api!(Kernel32, "GetCurrentThread", pure(running) get_current_thread),
    api!(Kernel32, "SetThreadPriority", narrow pure(roster) set_thread_priority),
    api!(Kernel32, "GetThreadPriority", narrow pure(roster) get_thread_priority),
    api!(Kernel32, "SwitchToThread", narrow pure(running) switch_to_thread),
];

/// ハンドルが `right` のどれかの権利で指すスレッドの ID (疑似ハンドルは呼んだスレッドで、全ての権利を持つ)。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドのハンドルか、呼んだスレッドの状態が無ければ `End`
/// - 後: 疑似ハンドルなら呼んだスレッド、`right` のどれかを持つスレッドのハンドルならそのスレッド (終わっていても) の ID。権利が無ければ ERROR_ACCESS_DENIED、スレッドでないハンドルか無いハンドルは ERROR_INVALID_HANDLE @test(sake::guests waitmany::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
pub fn thread_id(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, right: u32) -> Result<Result<u32, WinError>, End> {
    access::thread_id(handle, ctx.core().handles.get(handle), Asking { caller: id_of(ctx, ctx.thread())?, right }).map_err(|case| unsupported(api, case))
}

/// `right` の権利の全てが要るスレッドの関数に渡されたハンドルの指す先を引く ([`running::aimed`])。
///
/// # 契約
/// - 後: [`running::aimed`] の答え。扱わない使い方は `api` の名前を付ける @test(sake::guests procthr::the_default_host_matches_windows)
pub fn aimed(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, right: u32) -> Result<Aimed, End> {
    let current = ctx.thread();
    running::aimed(roster(ctx), current, handle, right).map_err(|halt| ended(api, halt))
}
