//! kernel32 がプロセス全体に頼むこと。kernel32 の処理の関数が自分の状態 ([`super::Kernel32`]) と
//! プロセスの核の外 (仮想メモリ・スレッド・モジュール・境界の入口など、プロセス全体の操作) へ手を伸ばすのは、
//! ここの関数を通すときだけ。

use crate::win::args::{DataLength, Number, Protection};
use kome::{ObjectId, Resource, ThreadId};

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::leaf::Requests;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::vm::Origin;
use sake_ordered::BTreeMap;
use crate::pe::Symbol;
use crate::win::error::WinError;
use crate::win::kernel32::vm::BasicInfo;
use crate::win::kernel32::vm::Look;
use crate::win::word::Word;
use crate::win::{GateTarget, Lifespan, Reply, Start, ThreadState, TlsReason, state};
use super::Kernel32;
use sake_kernel32_core::process::info::TablePath;
mod pages;
pub use pages::{allocate, system_block, Reserving, reserve_committing, release, virtual_free, virtual_query, virtual_alloc, virtual_protect, look, readable, hold_pages, allocated_bytes, stack_span};
mod modules;
pub use modules::{exe_file_name, beside_exe, companion, left_by_load, table_named, table_present, find_image_export, find_export, guest_entry, wide_entry, Entry, gate_address, loader_enter, loader_leave, module_named, module_reply, module_path, module_bases, module_entry, table_path};
pub(super) use modules::{place_plugs, remove_plug};
mod threads;
pub use threads::{release_exit, foreign_thread, busy_nanos, running_processes, exit_process, expand_slots, clear_slot, spawn, end_thread, current_thread_id, thread_count, seen_registers, process_life, thread_life, thread_description, describe_thread, count_thread_handle, id_of, own_thread, threads, teb, begin_at_gate, records, records_mut};

/// 動いているプログラムの番地の幅。
///
/// # 契約
/// - 後: [`crate::win::Windows::word`] の幅 @test(sake::guests x64locks::the_default_host_matches_windows)
#[must_use]
pub const fn word(ctx: &Ctx<'_, '_, Kernel32>) -> Word {
    ctx.view().word()
}

/// 読み込んだ表の DLL のハンドル (初めてならページを置く)。読み込んでいなければ `None`。
///
/// # 契約
/// - 前: `stem` は互換層が作る DLL の名前 @caller
/// - 拒む: ページを置けなければ `Resource` の失敗
/// - 後: import に書かれたか読み込まれたままなら、その DLL のハンドル @test(sake::guests dynamic::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str) -> Result<Option<u32>, End>)]
pub fn table_handle(ctx: &mut Ctx<'_, '_, Kernel32>, stem: &str) -> Result<Option<u32>, End> {
    let (win, env) = ctx.whole();
    win.table_handle(env, stem)
}

/// どの DLL の呼び出しからでも読む、システム全体のパイプの表 (待つハンドルがパイプの端のときの合図)。
///
/// # 契約
/// - 後: kernel32 のパイプの表 @test(sake::guests npasync::the_default_host_matches_windows)
#[must_use]
pub const fn pipes<'a, D: DllState>(ctx: &'a Ctx<'_, '_, D>) -> &'a super::pipe::Pipes {
    &ctx.view().own.kernel32.pipes
}

/// 言語の名前の表を読む。初めてなら真。
///
/// # 契約
/// - 後: プロセスで初めての呼び出しだけが真 @test(sake::guests verlangfirst::the_default_host_matches_windows)
pub fn load_language_names<D: DllState>(ctx: &mut Ctx<'_, '_, D>) -> bool {
    let core = ctx.parts().1;
    let first = !core.language_names_loaded;
    core.language_names_loaded = true;
    first
}

/// 読み込んだゲストの DLL。
#[must_use]
pub const fn modules<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a sake_winload::modules::Modules<crate::win::modules::Image> {
    &ctx.core().modules
}

/// 書き換える読み込んだゲストの DLL。
pub fn modules_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut sake_winload::modules::Modules<crate::win::modules::Image> {
    &mut ctx.parts().1.modules
}

/// 重なった入出力で開いたファイル。
#[must_use]
pub const fn async_files<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a BTreeMap<crate::svc::files::FileKey, crate::win::kernel32::overlapped::AsyncFile> {
    &ctx.core().asyncs
}

/// 書き換える重なった入出力で開いたファイル。
pub fn async_files_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut BTreeMap<crate::svc::files::FileKey, crate::win::kernel32::overlapped::AsyncFile> {
    &mut ctx.parts().1.asyncs
}

/// ディレクトリの変化の通知。
#[must_use]
pub const fn watches<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a crate::svc::watches::Watches {
    &ctx.core().watches
}

/// 書き換えるディレクトリの変化の通知。
pub fn watches_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut crate::svc::watches::Watches {
    &mut ctx.parts().1.watches
}

/// 時計の周期の表。
pub fn cycles_mut<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut crate::win::kernel32::cycles::Cycles {
    &mut ctx.parts().1.cycles
}

/// 終わった読み書き `io` を、待っているスレッドの表から外す。
pub fn transfer_ended(ctx: &mut Ctx<'_, '_, Kernel32>, io: kome::IoId) {
    ctx.parts().1.transfers.remove(&io);
}

/// 最後のハンドルを閉じた待機可能タイマを忘れる。
///
/// # 契約
/// - 後: タイマの予定と周期を取り消し、覚えを消す @test(sake::guests waittimer::the_default_host_matches_windows)
pub fn forget_waitable(ctx: &mut Ctx<'_, '_, Kernel32>, object: ObjectId) -> Result<(), End> {
    let (kernel32, core, env) = ctx.parts();
    kernel32.waitables.forget(&mut core.cycles, env.kernel, object, None)
}

/// 合図 `signal` を待っているスレッドが、どれかのプロセスにあるか ([`super::super::step`] の待ち)。
///
/// # 契約
/// - 後: 待ちの続きを持つスレッドの合図に `signal` があれば真 @test(sake::guests mutex::the_default_host_matches_windows)
#[must_use]
pub fn awaited(ctx: &Ctx<'_, '_, Kernel32>, signal: ObjectId) -> bool {
    ctx.view().cores().any(|core| core.awaits(signal))
}
