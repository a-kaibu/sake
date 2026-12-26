//! プロセスのハンドルを渡すメモリの関数 (kernel32 の VirtualAllocEx・VirtualFreeEx・VirtualProtectEx・VirtualQueryEx・
//! ReadProcessMemory・WriteProcessMemory) と、ページを留める関数 (VirtualLock・VirtualUnlock)。
//!
//! 読み書きは [`CHUNK`] バイトずつ進む。一まとまりの写し元のどこかが読めなければそのまとまりは何も写さず、写す先に
//! 書けない所があればそこまで写す。どちらも途中で止まれば ERROR_PARTIAL_COPY (guest/othermem.golden の large)。
//! WriteProcessMemory は書く前に始めのページの権限を見て、実行のページなら書く間だけ書けるようにする。

use sake_num::{Absent, OrAbsent as _};
use crate::end::End;
use crate::guest::{PAGE, Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::ProcessNumber;
use crate::win::cases::Kernel32Case;
use crate::win::kernel32::toolhelp::{REGISTRY_ID, SYSTEM_ID};
use crate::win::args::{DataLength, Number, Protection};
use crate::win::ctx::Ctx;
use crate::win::error::{Side, WinError};
use crate::win::handles::Handle;
use crate::win::kernel32::settings::{granted, own_access, own_process};
use crate::win::kernel32::vm::BasicInfo;
use crate::win::kernel32::vm::look::Look;
use crate::win::kernel32::{Kernel32, memory, needs};
use sake_cpu::exec::Access;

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

/// PROCESS_VM_OPERATION
const OPERATION: u32 = 0x08;
/// PROCESS_VM_READ
const READ: u32 = 0x10;
/// PROCESS_VM_WRITE
const WRITE: u32 = 0x20;
/// PROCESS_QUERY_INFORMATION と PROCESS_QUERY_LIMITED_INFORMATION のどちらか
const QUERY: u32 = 0x1400;
/// 一度に写す長さ (guest/othermem.golden の large の done)。
const CHUNK: u32 = 0xE000;
/// これより短い一まとまりは、別の置き場へ全て読んでから書く (guest/pagemarks.golden の overlap)。
const SMALL: u32 = 0x200;
/// 写しの一塊の長さ (同 smear)。
const LANE: usize = 16;

/// 権利 `access` のハンドルでページの権限を問えるか。
///
/// # 契約
/// - 拒む: 問う権利が無く、PROCESS_VM_OPERATION と PROCESS_VM_WRITE が揃ってもいなければ ERROR_ACCESS_DENIED @kani(memory_rights)
/// - 後: 他は `Ok` (guest/othermem.golden の handle access) @kani(memory_rights) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
const fn can_query(access: u32) -> Result<(), WinError> {
    let both = OPERATION | WRITE;
    if access & both == both { Ok(()) } else { granted(access, QUERY) }
}

/// WriteProcessMemory が始めのページを見て決めること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Writing {
    /// 書けない。写した数の受け取り先には触れない。
    Refused,
    /// そのまま書く。
    Plain,
    /// 書く間だけ PAGE_EXECUTE_READWRITE にする。途中で止まっても成功と答える。
    Opened,
    /// 何も書かずに、写した数 0 で成功する (見張りのある実行のページ)。
    Skipped,
}

/// 権限 `protect` のページから始まる書き込みの扱い。
///
/// # 契約
/// - 後: 書ける権限 (書くまでの写しを含む) なら見張りがあっても [`Writing::Plain`]、実行と読むだけの権限なら [`Writing::Opened`]、それに見張りがあれば [`Writing::Skipped`]、他は [`Writing::Refused`] (guest/othermem.golden の first protection) @kani(writing_by_protection) @test(sake::guests othermem::the_default_host_matches_windows)
///
/// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
const fn writing(protect: u32) -> Writing {
    match (protect & 0xFF, protect & 0x100 != 0) {
        (0x04 | 0x08 | 0x40 | 0x80, _) => Writing::Plain,
        (0x10 | 0x20, false) => Writing::Opened,
        (0x10 | 0x20, true) => Writing::Skipped,
        _ => Writing::Refused,
    }
}

/// 控えの塊の後に残る `rest` バイトから、次に読む長さ。
///
/// # 契約
/// - 後: 64 以上なら 64、16 以上なら 16、他は 0 で、`rest` を超えない @kani(copy_steps_and_whole_copies)
///
/// 篩型で絞らない: 残りはどの値でも (比べるだけ)
const fn step(rest: usize) -> usize {
    match rest {
        64.. => 64,
        16.. => LANE,
        _ => 0,
    }
}

/// `memory` の `at` から `N` バイト。
///
/// # 契約
/// - 後: 範囲の外なら 0 の並び @kani(copy_steps_and_whole_copies)
///
/// 篩型で絞らない: 位置はどの値でも (外なら 0)
fn load<const N: usize>(memory: &[u8], at: usize) -> [u8; N] {
    memory.get(at..).and_then(<[u8]>::first_chunk).copied().absent(Absent::PastEnd, [0; N])
}

/// `memory` の `at` へ `bytes` を置く。
///
/// # 契約
/// - 後: 範囲の中の分だけを置く @kani(copy_steps_and_whole_copies)
/// - 変える: memory
///
/// 篩型で絞らない: 位置はどの値でも (外には置かない)
#[flux_rs::spec(fn(&mut [u8], usize, &[u8]))]
fn store(memory: &mut [u8], at: usize, bytes: &[u8]) {
    for (slot, byte) in memory.iter_mut().skip(at).zip(bytes) {
        *slot = *byte;
    }
}

/// `source` を、`ahead` バイト後ろに重なる所へ前から写したときに、写す先に残る並び。`skew` は写す先の番地の 16 で割った余り。
///
/// 写す先を [`LANE`] の境に揃え、一塊を控えながら進む (docs/measured/kernel32.md)。
///
/// # 契約
/// - 前: `source` は [`LANE`] バイト以上 @caller
/// - 後: `source` と同じ長さ。重ならなければ `source` のまま、重なれば書いた後に読む所は写したばかりの内容 @kani(copy_steps_and_whole_copies) @test(far_overlaps_repeat_the_first_bytes) @test(sake::guests pagemarks::the_default_host_matches_windows)
///
/// 篩型で絞らない: 重なりの幅はどの値でも (外は読み書きしない)
fn smeared(source: &[u8], ahead: usize, skew: usize) -> Vec<u8> {
    let mut memory = source.to_vec();
    memory.resize(source.len().saturating_add(ahead), 0);
    let mut held: [u8; LANE] = load(&memory, 0);
    // 控えの塊の、写す先の位置 (写し元の位置で数える)。
    let mut at = 0_usize;
    if skew != 0 {
        let aligned = LANE.saturating_sub(skew);
        let next = load(&memory, aligned);
        store(&mut memory, ahead, &held);
        held = next;
        at = aligned;
    }
    loop {
        let next = at.saturating_add(LANE);
        let place = at.saturating_add(ahead);
        match step(source.len().saturating_sub(next)) {
            64 => {
                let [one, two, three, four]: [[u8; LANE]; 4] = [0, 16, 32, 48].map(|offset| load(&memory, next.saturating_add(offset)));
                for (offset, lane) in [(0_usize, held), (16, one), (32, two), (48, three)] {
                    store(&mut memory, place.saturating_add(offset), &lane);
                }
                held = four;
                at = at.saturating_add(64);
            }
            LANE => {
                store(&mut memory, place, &held);
                held = load(&memory, next);
                at = next;
            }
            _ => break,
        }
    }
    if source.len() > at.saturating_add(LANE) {
        let last = source.len().saturating_sub(LANE);
        let tail: [u8; LANE] = load(&memory, last);
        store(&mut memory, last.saturating_add(ahead), &tail);
    }
    store(&mut memory, at.saturating_add(ahead), &held);
    memory.split_off(ahead)
}

/// `from` から `to` へ `size` バイトを写し、写せた数を返す。
///
/// 写す先が写し元の後ろに重なれば、一まとまりの中では写したばかりの内容がまた写される ([`smeared`]、
/// guest/othermem.golden の large overlap=0x00000000)。[`SMALL`] より短い一まとまりは、全て読んでから書く。
///
/// # 契約
/// - 拒む: ページの見え方を読めなければ `End`
/// - 後: [`CHUNK`] ごとに、写し元が全て読めれば写す。読めない所のあるまとまりの前か、書けない所の前で止まる。写し元の見張りは外さず、写す先の見張りは外れる @test(sake::guests othermem::the_default_host_matches_windows) @test(sake::guests pagemarks::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, u32) -> Result<u32, End>)]
fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, from: u32, to: u32, size: u32) -> Result<u32, End> {
    let mut done = 0u32;
    while done < size {
        let chunk = size.wrapping_sub(done).min(CHUNK);
        let (Some(source), Some(target)) = (from.checked_add(done), to.checked_add(done)) else { return Ok(done) };
        if !needs::readable(ctx, source, chunk)? {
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
    let ahead = to.wrapping_sub(from);
    let bytes = if len >= SMALL && 0 < ahead && ahead < len { smeared(&bytes, host_len(ahead), host_len(to % 16)) } else { bytes };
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
    if let Err(error) = own_process(ctx, "ReadProcessMemory", process.0, READ)? {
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
    let access = match own_access(ctx, "WriteProcessMemory", process.0)?.and_then(|access| can_query(access).map(|()| access)) {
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
    match own_process(ctx, "VirtualAllocEx", process.0, OPERATION)? {
        Ok(()) => memory::virtual_alloc(ctx, (addr, size, kind, protect)),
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
    match own_process(ctx, "VirtualFreeEx", process.0, OPERATION)? {
        Ok(()) => memory::virtual_free(ctx, (addr, size, kind)),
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
    let Err(error) = own_process(ctx, "VirtualProtectEx", process.0, OPERATION)? else {
        return memory::virtual_protect(ctx, (addr, size, protect, old));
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
    let allowed = own_access(ctx, "VirtualQueryEx", process.0)?.and_then(can_query);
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
    if needs::hold_pages(ctx, addr.get(), size.0, true) { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::WORKING_SET_QUOTA, FALSE) }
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
    if needs::hold_pages(ctx, addr.get(), size.0, false) { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::NOT_LOCKED, FALSE) }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    /// 読む塊と書く塊の離れる重なり (80 バイト以上) は、写し元の始めの `ahead` バイトを繰り返す。重ならなければそのまま。
    #[test]
    fn far_overlaps_repeat_the_first_bytes() {
        let source: Vec<u8> = (0..=250_u8).cycle().take(0x237).collect();
        for skew in 0..LANE {
            for ahead in [80, 81, 100, 0x200, 0x237, 0x300] {
                let repeated: Vec<u8> = source.iter().copied().take(ahead).cycle().take(source.len()).collect();
                assert_eq!(smeared(&source, ahead, skew), repeated, "{skew} {ahead}");
            }
        }
    }

    /// 16 バイト後ろへの写しは、終わりの塊より前では次の塊を先に読んでいるので、写し元がそのまま残る (guest/pagemarks.golden の smear)。
    #[test]
    fn near_overlaps_read_ahead_until_the_tail() {
        let source: Vec<u8> = (0..32_u8).flat_map(|lane| [lane; LANE]).collect();
        let lanes: Vec<u8> = smeared(&source, LANE, 0).chunks(LANE).filter_map(|lane| lane.first().copied()).collect();
        assert_eq!(lanes, (0..=28).chain([28, 28, 28]).collect::<Vec<u8>>());
    }
}
