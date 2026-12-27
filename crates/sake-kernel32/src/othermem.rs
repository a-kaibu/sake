//! プロセスのハンドルを渡すメモリの関数 (kernel32 の VirtualAllocEx・VirtualFreeEx・VirtualProtectEx・VirtualQueryEx・
//! ReadProcessMemory・WriteProcessMemory) と、ページを留める関数 (VirtualLock・VirtualUnlock)。
//!
//! 読み書きは [`copy::CHUNK`] バイトずつ進む。一まとまりの写し元のどこかが読めなければそのまとまりは何も写さず、写す先に
//! 書けない所があればそこまで写す。どちらも途中で止まれば ERROR_PARTIAL_COPY (guest/othermem.golden の large)。
//! WriteProcessMemory は書く前に始めのページの権限を見て、実行のページなら書く間だけ書けるようにする。

use sake::win::portable::ByteSize;
use sake::end::End;
use sake::guest::{PAGE, Va, host_len};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::ProcessNumber;
use sake::win::cases::Kernel32Case;
use crate::toolhelp::{REGISTRY_ID, SYSTEM_ID};
use sake::win::args::{DataLength, Number, Protection};
use sake::win::ctx::Ctx;
use sake::win::error::{Side, WinError};
use sake::win::handles::Handle;
use crate::settings::{Held, granted, own_access, own_process};
use sake::win::kernel32::vm::BasicInfo;
use sake::win::kernel32::vm::look::Look;
use crate::memory;
use sake::win::kernel32::{Kernel32, needs};
use sake_kernel32_core::memory::copy::{self, Pair, Progress, Writing, arranged, chunk_left, writing};
use sake_cpu::exec::Access;

/// プロセスのハンドルの権利 (PROCESS_VM_OPERATION・PROCESS_VM_READ・PROCESS_VM_WRITE)。
const OPERATION: u32 = 0x08;
const READ: u32 = 0x10;
const WRITE: u32 = 0x20;

/// 関数の表。
pub static APIS: [Api; 9] = [
    api!(Kernel32, "VirtualAllocEx", virtual_alloc_ex),
    api!(Kernel32, "VirtualFreeEx", virtual_free_ex),
    api!(Kernel32, "VirtualProtectEx", virtual_protect_ex),
    api!(Kernel32, "VirtualQueryEx", virtual_query_ex),
    api!(Kernel32, "ReadProcessMemory", read_process_memory),
    api!(Kernel32, "WriteProcessMemory", write_process_memory),
    api!(Kernel32, "VirtualLock", virtual_lock),
    api!(Kernel32, "VirtualUnlock", virtual_unlock),
    api!(Kernel32, "Toolhelp32ReadProcessMemory", toolhelp_read_process_memory),
];

/// 権利 `access` のハンドルでページの権限を問えるか。
///
/// # 契約
/// - 拒む: 問う権利が無く、PROCESS_VM_OPERATION と PROCESS_VM_WRITE が揃ってもいなければ ERROR_ACCESS_DENIED @kani(memory_rights)
/// - 後: 他は `Ok` (guest/othermem.golden の handle access) @kani(memory_rights) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
const fn can_query(access: Held) -> Result<(), WinError> {
    if copy::can_query(access.0) { Ok(()) } else { Err(WinError::ACCESS_DENIED) }
}

/// `from` から `to` へ `size` バイトを写し、写せた数を返す。
///
/// 写す先が写し元の後ろに重なれば、一まとまりの中では写したばかりの内容がまた写される ([`smeared`]、
/// guest/othermem.golden の large overlap=0x00000000)。[`SMALL`] より短い一まとまりは、全て読んでから書く。
///
/// # 契約
/// - 拒む: ページの見え方を読めなければ `End`
/// - 後: [`copy::CHUNK`] ごとに、写し元が全て読めれば写す。読めない所のあるまとまりの前か、書けない所の前で止まる。写し元の見張りは外さず、写す先の見張りは外れる @test(sake::guests othermem::the_default_host_matches_windows) @test(sake::guests pagemarks::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, u32) -> Result<u32, End>)]
fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, from: u32, to: u32, size: u32) -> Result<u32, End> {
    let mut done = 0u32;
    while done < size {
        let chunk = chunk_left(Progress { size, done });
        let (Some(source), Some(target)) = (from.checked_add(done), to.checked_add(done)) else { return Ok(done) };
        if !needs::readable(ctx, Va::new(source), chunk)? {
            return Ok(done);
        }
        let copied = copy(ctx, source, target, chunk)?;
        done = done.wrapping_add(copied);
        if copied != chunk {
            return Ok(done);
        }
    }
    Ok(done)
}

/// 読める `from` の一まとまりの `len` バイトを、ページごとに `to` へ書き、書けた数を返す。
///
/// # 契約
/// - 拒む: メモリの操作の失敗なら `End`
/// - 後: 書けない所の前までを書いた。書く先の見張りに触れれば外れる @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, u32) -> Result<u32, End>)]
fn copy(ctx: &mut Ctx<'_, '_, Kernel32>, from: u32, to: u32, len: u32) -> Result<u32, End> {
    let Ok(bytes) = abi::read_vec(ctx.process(), ctx.env(), Va::new(from), host_len(len)).or_fault()? else { return Ok(0) };
    let bytes = arranged(bytes, Pair { from, to });
    let mut done = 0u32;
    let mut rest = bytes.as_slice();
    while !rest.is_empty() {
        let Some(target) = to.checked_add(done) else { return Ok(done) };
        let part = len.wrapping_sub(done).min(PAGE.wrapping_sub(target % PAGE));
        let (now, later) = rest.split_at(host_len(part).min(rest.len()));
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(target), now).or_fault()?.is_err() {
            return Ok(done);
        }
        done = done.wrapping_add(part);
        rest = later;
    }
    Ok(done)
}

/// 写した数を `count` (NULL なら書かない) へ書いて答える。
///
/// # 契約
/// - 後: `count` に `done` を書き、`outcome` が `Ok` なら TRUE、そうでなければ最後のエラーを付けて FALSE。`count` に書けなければアクセス違反 (guest/rawptrk.golden の count) @test(sake::guests othermem::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, Result<(), WinError>) -> Result<Reply, End>)]
fn counted(ctx: &mut Ctx<'_, '_, Kernel32>, count: u32, done: u32, outcome: Result<(), WinError>) -> Result<Reply, End> {
    if count != 0 && let Err(reply) = ctx.write_or_raise(Va::new(count), &done.to_le_bytes())? {
        return Ok(reply);
    }
    match outcome {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// 頼まれた `size` のうち `done` を写した結末。
///
/// # 契約
/// - 拒む: 足りなければ ERROR_PARTIAL_COPY @kani(memory_rights)
/// - 後: 全て写したなら `Ok` @kani(memory_rights)
///
/// 篩型で絞らない: 個数はどの値でも (比べるだけ)
const fn whole(done: u32, size: u32) -> Result<(), WinError> {
    if done == size { Ok(()) } else { Err(WinError::PARTIAL_COPY) }
}

/// # 契約
/// - 拒む: 子のプロセスのハンドルと、写す途中の失敗なら `End`
/// - 後: 読めた分を写して数を書き、全て読めれば TRUE。途中で止まれば ERROR_PARTIAL_COPY、ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_READ が無ければ ERROR_ACCESS_DENIED で、数は 0 @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
fn read_process_memory(ctx: &mut Ctx<'_, '_, Kernel32>, (process, from, to, size, count): (Handle, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    if let Err(error) = own_process(ctx, "ReadProcessMemory", process, READ)? {
        return counted(ctx, count.get(), 0, Err(error));
    }
    let done = transfer(ctx, from.get(), to.get(), size.0)?;
    counted(ctx, count.get(), done, whole(done, size.0))
}

/// `Toolhelp32ReadProcessMemory(プロセスの番号, 読む所, 書く先, 大きさ, 読んだ数)`。
///
/// ハンドルでなく番号で指す ReadProcessMemory。番号 0 も開けない番号と同じに断る (guest/procmisc.golden の current)。
///
/// # 契約
/// - 拒む: 他のプロセスと System・Registry の番号は `Unsupported`
/// - 後: 自分の番号なら ReadProcessMemory と同じ (全て読めれば TRUE、途中で止まれば ERROR_PARTIAL_COPY)。無い番号は ERROR_INVALID_PARAMETER で FALSE、数の受け取り先には触れない @test(sake::guests procmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (ProcessNumber, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
fn toolhelp_read_process_memory(ctx: &mut Ctx<'_, '_, Kernel32>, (process, from, to, size, count): (ProcessNumber, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    if process.0 != ctx.core().pid {
        if matches!(process.0, SYSTEM_ID | REGISTRY_ID) || needs::running_processes(ctx).iter().any(|member| member.pid == process.0) {
            return Err(unsupported("Toolhelp32ReadProcessMemory", Kernel32Case::OtherProcessMemory));
        }
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let done = transfer(ctx, from.get(), to.get(), size.0)?;
    counted(ctx, count.get(), done, whole(done, size.0))
}

/// # 契約
/// - 拒む: 子のプロセスのハンドル、権限を変えられない確保の実行のページ、写す途中の失敗なら `End`
/// - 後: 始めのページの権限で決まる [`writing`]。書けた分を写して数を書き、全て書ければ TRUE、途中で止まれば ERROR_PARTIAL_COPY ([`Writing::Opened`] なら途中で止まっても TRUE。guest/pagemarks.golden の across)。ハンドルが違えば ERROR_INVALID_HANDLE、ページの権限を問えないハンドルは ERROR_ACCESS_DENIED、始めのページに書けなければ ERROR_NOACCESS (利用者の範囲の外なら ERROR_INVALID_PARAMETER) で、数の受け取り先には触れない。PROCESS_VM_WRITE が無ければ数を 0 にして ERROR_ACCESS_DENIED @test(sake::guests othermem::the_default_host_matches_windows) @test(sake::guests pagemarks::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中か、権限を戻す途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
fn write_process_memory(ctx: &mut Ctx<'_, '_, Kernel32>, (process, to, from, size, count): (Handle, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    let access = match own_access(ctx, "WriteProcessMemory", process)?.and_then(|access| can_query(access).map(|()| access)) {
        Ok(access) => access,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let (protect, end) = match needs::look(ctx, to.get())? {
        Look::Page { protect, end } => (protect, end),
        Look::Empty => return ctx.fail(WinError::UNWRITABLE_PAGE, FALSE),
        Look::Outside => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let way = writing(protect);
    if way == Writing::Refused {
        return ctx.fail(WinError::UNWRITABLE_PAGE, FALSE);
    }
    if way != Writing::Plain && let Err(error) = granted(access, OPERATION) {
        return ctx.fail(error, FALSE);
    }
    if let Err(error) = granted(access, WRITE) {
        return counted(ctx, count.get(), 0, Err(error));
    }
    let done = match way {
        Writing::Refused | Writing::Skipped => return counted(ctx, count.get(), 0, Ok(())),
        Writing::Plain => transfer(ctx, from.get(), to.get(), size.0)?,
        Writing::Opened => {
            let len = size.0.max(1).min(end.wrapping_sub(to.get()));
            let old = match needs::virtual_protect(ctx, to, DataLength(len), Protection(0x40))? {
                Ok(old) => old,
                Err((error, _)) => return ctx.fail(error, FALSE),
            };
            let done = transfer(ctx, from.get(), to.get(), size.0)?;
            if let Err((error, _)) = needs::virtual_protect(ctx, to, DataLength(len), Protection(old))? {
                return ctx.fail(error, FALSE);
            }
            return counted(ctx, count.get(), done, Ok(()));
        }
    };
    counted(ctx, count.get(), done, whole(done, size.0))
}

/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`memory`] の VirtualAlloc の拒むもの
/// - 後: ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_OPERATION が無ければ ERROR_ACCESS_DENIED で 0。他は VirtualAlloc と同じ @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保の途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Number, Protection)) -> Result<Reply, End>)]
fn virtual_alloc_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (process, addr, size, kind, protect): (Handle, Va, DataLength, Number, Protection)) -> Result<Reply, End> {
    match own_process(ctx, "VirtualAllocEx", process, OPERATION)? {
        Ok(()) => memory::virtual_alloc(ctx, (addr, ByteSize(size.0), kind, protect)),
        Err(error) => ctx.fail(error, 0),
    }
}

/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`memory`] の VirtualFree の拒むもの
/// - 後: ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_OPERATION が無ければ ERROR_ACCESS_DENIED で FALSE。他は VirtualFree と同じ @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 解放の途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Number)) -> Result<Reply, End>)]
fn virtual_free_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (process, addr, size, kind): (Handle, Va, DataLength, Number)) -> Result<Reply, End> {
    match own_process(ctx, "VirtualFreeEx", process, OPERATION)? {
        Ok(()) => memory::virtual_free(ctx, (addr, ByteSize(size.0), kind)),
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`memory`] の VirtualProtect の拒むもの
/// - 後: 前の権限の受け取り先に書けなければ ERROR_NOACCESS。ハンドルが違えば ERROR_INVALID_HANDLE、PROCESS_VM_OPERATION が無ければ ERROR_ACCESS_DENIED で、受け取り先に 0 を書いて FALSE。他は VirtualProtect と同じ @test(sake::guests othermem::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 権限を変える途中か、最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Protection, Va)) -> Result<Reply, End>)]
fn virtual_protect_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (process, addr, size, protect, old): (Handle, Va, DataLength, Protection, Va)) -> Result<Reply, End> {
    let Err(error) = own_process(ctx, "VirtualProtectEx", process, OPERATION)? else {
        return memory::virtual_protect(ctx, (addr, ByteSize(size.0), protect, old));
    };
    if let Err(fault) = abi::write_bytes(ctx.process(), ctx.env(), old, &0u32.to_le_bytes()).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE);
    }
    ctx.fail(error, FALSE)
}

/// # 契約
/// - 拒む: 子のプロセスのハンドルと、[`memory`] の VirtualQuery の拒むもの
/// - 後: 長さが構造体より短ければ ERROR_BAD_LENGTH、ハンドルが違えば ERROR_INVALID_HANDLE、ページの権限を問えないハンドルは ERROR_ACCESS_DENIED で 0。他は VirtualQuery と同じ @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, Va, DataLength)) -> Result<Reply, End>)]
fn virtual_query_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (process, addr, info, length): (Handle, Va, Va, DataLength)) -> Result<Reply, End> {
    let allowed = own_access(ctx, "VirtualQueryEx", process)?.and_then(can_query);
    match allowed {
        Err(error) if length.0 >= BasicInfo::LEN => ctx.fail(error, 0),
        Ok(()) | Err(_) => memory::virtual_query(ctx, (addr, info, length)),
    }
}

/// # 契約
/// - 拒む: メモリの操作の失敗なら `End`
/// - 後: 範囲のページを全て読んでから留めて TRUE。大きさ 0 は ERROR_INVALID_PARAMETER、確定していないか触れないページがあれば ERROR_NOACCESS、見張りのページなら見張りを外して STATUS_GUARD_PAGE_VIOLATION、一度に留められる数を超えれば ERROR_WORKING_SET_QUOTA で、何も留めずに FALSE @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn virtual_lock(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size): (Va, DataLength)) -> Result<Reply, End> {
    if size.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if let Err(fault) = abi::probe(ctx.process(), ctx.env(), addr, host_len(size.0), Access::Read).or_fault()? {
        return ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE);
    }
    if needs::hold_pages(ctx, addr, size.0, true) { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::WORKING_SET_QUOTA, FALSE) }
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 範囲のページが全て留めてあれば留めるのをやめて TRUE。大きさ 0 は ERROR_INVALID_PARAMETER、留めていないページがあれば ERROR_NOT_LOCKED で、何も変えずに FALSE @test(sake::guests othermem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength)) -> Result<Reply, End>)]
fn virtual_unlock(ctx: &mut Ctx<'_, '_, Kernel32>, (addr, size): (Va, DataLength)) -> Result<Reply, End> {
    if size.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if needs::hold_pages(ctx, addr, size.0, false) { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::NOT_LOCKED, FALSE) }
}
