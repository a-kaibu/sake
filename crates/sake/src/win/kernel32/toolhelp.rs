//! プロセスの一覧の写し (kernel32 の `CreateToolhelp32Snapshot`・`Process32First`・`Process32Next` と W 版)。モジュールの一覧は
//! [`modules`]。
//!
//! 写しは作ったときの一覧で、後から変わらない。写しごとに次に返す位置を持つ (guest/toolhelp.golden)。
//!
//! sake の中で動いているプロセスは、どの Windows 10 以後にもある番号 0 の `[System Process]`・番号 4 の `System`・`Registry` と、
//! 実行ファイルである。実行ファイルを起こしたプロセスは終わっていて一覧に無い (Windows でも親の番号のプロセスは在るとは限らない)。

pub(super) mod modules;
#[cfg(kani)]
mod proofs;

use sake_save::Save;
use crate::win::args::{Flags, ProcessNumber};
use sake_ordered::BTreeMap;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::codepage::{ansi, wide};
use sake_kernel32_core::process::Width;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::state;

/// プロセスの一覧の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "CreateToolhelp32Snapshot", create_snapshot),
    api!(Kernel32, "Process32First", process_first),
    api!(Kernel32, "Process32Next", process_next),
    api!(Kernel32, "Process32FirstW", process_first_wide),
    api!(Kernel32, "Process32NextW", process_next_wide),
];

/// TH32CS_SNAPPROCESS
const SNAP_PROCESS: u32 = 2;
/// TH32CS_SNAPMODULE
const SNAP_MODULE: u32 = 8;
/// TH32CS_INHERIT (子に継がせる印。sake の答えは変わらない)
const INHERIT: u32 = 0x8000_0000;
/// PROCESSENTRY32 の szExeFile の長さ (終わりの 0 を含む)。
const NAME_LEN: usize = 260;
/// PROCESSENTRY32 の大きさ。
const ENTRY_LEN: u32 = 296;
/// PROCESSENTRY32W の大きさ。
const WIDE_ENTRY_LEN: u32 = 556;
/// `System` の番号。
pub(super) const SYSTEM_ID: u32 = 4;
/// `Registry` の番号。
pub(super) const REGISTRY_ID: u32 = 0x64;
/// 普通の優先度のプロセスのスレッドの基本の優先度。
const NORMAL_PRIORITY: u32 = 8;

/// 写しの鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct SnapshotKey(u32);

/// 一覧の一つのプロセス。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Running {
    /// 番号。
    #[save(1)]
    id: u32,
    /// スレッドの数。
    #[save(2)]
    threads: u32,
    /// 親の番号。
    #[save(3)]
    parent: u32,
    /// スレッドの基本の優先度。
    #[save(4)]
    priority: u32,
    /// 実行ファイルの名前 (ANSI、終わりの 0 を含めない)。
    #[save(5)]
    name: Vec<u8>,
}

/// 一つの写し。
#[derive(Debug, Save)]
struct Snapshot {
    /// 作ったときの一覧。
    #[save(1)]
    processes: Vec<Running>,
    /// 次に返す位置。
    #[save(2)]
    next: usize,
    /// 作ったときのモジュールの一覧 (モジュールを求めない写しは空)。
    #[save(3, absent = Vec::new())]
    modules: Vec<modules::Loaded>,
    /// 次に返すモジュールの位置。
    #[save(4, absent = 0)]
    next_module: usize,
}

/// 開いている写し。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Snapshots {
    /// 鍵から写しへ。
    #[save(1)]
    open: BTreeMap<SnapshotKey, Snapshot>,
    /// 次の鍵の番号。
    #[save(2)]
    next: u32,
}

impl Snapshots {
    /// 閉じた写しを忘れる。
    ///
    /// # 契約
    /// - 後: 鍵の写しは無い @test(sake::guests toolhelp::the_default_host_matches_windows)
    /// - 変える: self.open
    pub(in crate::win) fn close(&mut self, key: SnapshotKey) {
        self.open.remove(&key);
    }
}

/// 今のプロセスの一覧 (番号の順)。
///
/// # 契約
/// - 拒む: 実行ファイルの名前を ANSI にできなければ `Unsupported`
/// - 後: `[System Process]`・`System`・`Registry` と、終わっていない各々のプロセス (スレッドの数は今あるもの、優先度は種類のもの、親は起こしたプロセス) @test(sake::guests childsnap::the_default_host_matches_windows)
/// - 変える: なし
fn running(ctx: &Ctx<'_, '_, Kernel32>) -> Result<Vec<Running>, End> {
    let mut processes = vec![
        // 番号 0 のスレッドはプロセッサごとに一つ。
        Running { id: 0, threads: super::affinity::PROCESSORS.count_ones(), parent: 0, priority: 0, name: b"[System Process]".to_vec() },
        Running { id: SYSTEM_ID, threads: 1, parent: 0, priority: NORMAL_PRIORITY, name: b"System".to_vec() },
        Running { id: REGISTRY_ID, threads: 1, parent: SYSTEM_ID, priority: NORMAL_PRIORITY, name: b"Registry".to_vec() },
    ];
    for member in needs::running_processes(ctx) {
        let units: Vec<u16> = member.name.encode_utf16().collect();
        let name = ansi(&units, ctx.core().code_page).ok_or(unsupported("CreateToolhelp32Snapshot", Kernel32Case::ExeNameNotInAnsiTable))?;
        let threads = u32::try_from(member.threads).map_err(|_| state("スレッドの数"))?;
        processes.push(Running { id: member.pid, threads, parent: member.parent, priority: member.priority, name });
    }
    Ok(processes)
}

/// 写しに入れる一覧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Contents {
    /// プロセスの一覧。
    pub(super) processes: bool,
    /// モジュールの一覧。
    pub(super) modules: bool,
}

/// 旗 `flags` の求める一覧。
///
/// # 契約
/// - 拒む: TH32CS_SNAPPROCESS・TH32CS_SNAPMODULE・TH32CS_INHERIT の他の印があるか、どちらの一覧も求めなければ `None`
/// - 後: 求める一覧 @kani(toolhelp_flags)
///
/// 篩型で絞らない: 旗はどの値でも (印を見るだけ)
pub(super) const fn contents(flags: u32) -> Option<Contents> {
    let lists = flags & !INHERIT;
    if lists == 0 || lists & !(SNAP_PROCESS | SNAP_MODULE) != 0 {
        return None;
    }
    Some(Contents { processes: lists & SNAP_PROCESS != 0, modules: lists & SNAP_MODULE != 0 })
}

/// # 契約
/// - 拒む: [`contents`] の拒む旗と、他の動いているプロセスのモジュールは `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 求めた一覧の写しのハンドル。モジュールを求めて番号が 0 でも自分でもない (動いていない) なら INVALID_HANDLE_VALUE と ERROR_INVALID_PARAMETER。プロセスの一覧だけなら番号の引数は見ない @test(sake::guests toolhelp::the_default_host_matches_windows) @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鍵を進めた後でハンドルが尽きる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, ProcessNumber)) -> Result<Reply, End>)]
fn create_snapshot(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, process): (Flags, ProcessNumber)) -> Result<Reply, End> {
    const API: &str = "CreateToolhelp32Snapshot";
    let Some(wanted) = contents(flags.0) else {
        return Err(unsupported(API, Kernel32Case::SnapshotFlags));
    };
    if wanted.modules && process.0 != 0 && process.0 != ctx.core().pid {
        if needs::running_processes(ctx).iter().any(|member| member.pid == process.0) {
            return Err(unsupported(API, Kernel32Case::OtherProcessModules));
        }
        return ctx.fail(WinError::INVALID_PARAMETER, u32::MAX);
    }
    let processes = if wanted.processes { running(ctx)? } else { Vec::new() };
    let modules = if wanted.modules { modules::loaded(ctx, API)? } else { Vec::new() };
    let snapshots = &mut ctx.dll_mut().snapshots;
    let key = SnapshotKey(snapshots.next);
    snapshots.next = snapshots.next.checked_add(1).ok_or(state("写しの鍵の番号"))?;
    let handle = ctx.parts().1.handles.insert(Object::Snapshot(key)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.dll_mut().snapshots.open.insert(key, Snapshot { processes, next: 0, modules, next_module: 0 });
    Ok(Reply::Return(handle.0))
}

/// 写しの位置を一つ進めた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stepped {
    /// 答える項目の位置 (終わりなら `None`)。
    pub(super) shown: Option<usize>,
    /// 次に返す位置。
    pub(super) next: usize,
}

/// `count` 個の写しの、次に返す位置が `next` のときの答え。`first` は Process32First。
///
/// # 契約
/// - 後: Process32First は最初の項目、Process32Next は `next` の項目を答え、次はその後。`count` に着いていれば答えは無く、位置は動かない @test(sake::guests toolhelp::the_default_host_matches_windows) @kani(toolhelp_positions)
///
/// 篩型で絞らない: 位置はどの値でも (`count` と比べる)
pub(super) const fn step(count: usize, next: usize, first: bool) -> Stepped {
    let at = if first { 0 } else { next };
    if at < count { Stepped { shown: Some(at), next: at.saturating_add(1) } } else { Stepped { shown: None, next: at } }
}

/// PROCESSENTRY32 の dwSize の後 (cntUsage から dwFlags までと、終わりの 0 までの名前)。Windows は dwSize と名前の後の
/// バイトに触れない (guest/toolhelp.golden の size.more・kept)。
///
/// # 契約
/// - 後: 使われない欄は 0 で、番号・スレッドの数・親・優先度と、[`NAME_LEN`] に収まる名前と終わりの 0 @test(sake::guests toolhelp::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と数はどの値でも (写すだけ)
fn entry_bytes(process: &Running) -> Vec<u8> {
    let mut bytes = crate::guest::le_bytes(&[0, process.id, 0, 0, process.threads, process.parent, process.priority, 0]);
    bytes.extend(process.name.iter().take(NAME_LEN.saturating_sub(1)));
    bytes.push(0);
    bytes
}

/// 項目の dwSize とハンドルの確かめ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Checked {
    /// この写しを読む。
    Read(SnapshotKey),
    /// このエラーで FALSE。
    Fail(WinError),
    /// Windows で測っていない。
    Unmeasured,
}

/// 項目の dwSize `size` と、ハンドルの写し `key` (写しでなければ `None`) の確かめ。`least` は項目の大きさ、`short` はそれより
/// 小さい dwSize のエラー。
///
/// # 契約
/// - 後: `least` 以上の大きさと写しなら `Read`。小さい大きさは `short`、写しでないハンドルは ERROR_INVALID_HANDLE、両方は `Unmeasured` @test(sake::guests toolhelp::the_default_host_matches_windows) @kani(toolhelp_entry_checks)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
pub(super) const fn checked(size: u32, least: u32, short: WinError, key: Option<SnapshotKey>) -> Checked {
    match (size < least, key) {
        (true, Some(_)) => Checked::Fail(short),
        (true, None) => Checked::Unmeasured,
        (false, None) => Checked::Fail(WinError::INVALID_HANDLE),
        (false, Some(key)) => Checked::Read(key),
    }
}

/// ハンドル `handle` の写しの鍵。写しでなければ `None`。
fn snapshot_key(ctx: &Ctx<'_, '_, Kernel32>, handle: Handle) -> Option<SnapshotKey> {
    match ctx.core().handles.get(handle) {
        Some(Object::Snapshot(key)) => Some(key),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Change(_) | Object::Port(_) | Object::Socket(_) | Object::Section(..) | Object::Directory(_) | Object::Key(..) | Object::Desktop | Object::Station) | None => None,
    }
}

/// 項目の dwSize を読んで、読む写しの鍵を決める。`Err` はそのまま返す答え。
fn opened(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, entry: Va, least: u32, short: WinError) -> Result<Result<SnapshotKey, Reply>, End> {
    let size = match ctx.read_or_raise::<u32>(entry)? {
        Ok(size) => size,
        Err(reply) => return Ok(Err(reply)),
    };
    let key = snapshot_key(ctx, handle);
    match checked(size, least, short, key) {
        Checked::Read(key) => Ok(Ok(key)),
        Checked::Fail(error) => Ok(Err(ctx.fail(error, FALSE)?)),
        Checked::Unmeasured => Err(unsupported(api, Kernel32Case::SnapshotSizeAndHandle)),
    }
}

/// 項目の dwSize の後へ `bytes` を書いて TRUE を返す。
fn filled(ctx: &mut Ctx<'_, '_, Kernel32>, entry: Va, bytes: &[u8]) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(Va::new(entry.get().wrapping_add(4)), bytes)?, Reply::Return(TRUE)))
}

/// PROCESSENTRY32W の dwSize の後: ANSI と同じ欄と、0 で埋めた 260 単位の名前 (guest/toolmod.golden の process.*)。
///
/// # 契約
/// - 後: 552 バイト @test(sake::guests toolmod::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と数はどの値でも (写すだけ)
fn wide_entry_bytes(process: &Running, name: &[u16]) -> Vec<u8> {
    let mut bytes = crate::guest::le_bytes(&[0, process.id, 0, 0, process.threads, process.parent, process.priority, 0]);
    bytes.extend(modules::filled_units(name, NAME_LEN));
    bytes
}

/// Process32First (`first`) と Process32Next の答え。
///
/// # 契約
/// - 拒む: 項目を読めないか書けなければ access violation。小さい dwSize と写しでないハンドルが重なれば `Unsupported`
/// - 後: 項目の dwSize が項目より小さければ ERROR_BAD_LENGTH、写しでないハンドルは ERROR_INVALID_HANDLE、終わりなら ERROR_NO_MORE_FILES で、どれも項目に触れず FALSE。他は [`step`] の項目を書いて TRUE、最後のエラーは変えない @test(sake::guests toolhelp::the_default_host_matches_windows) @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を進めた後で項目を書けない
fn answer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, entry: Va, first: bool, width: Width) -> Result<Reply, End> {
    let least = match width {
        Width::Ansi => ENTRY_LEN,
        Width::Wide => WIDE_ENTRY_LEN,
    };
    let key = match opened(ctx, api, handle, entry, least, WinError::BAD_LENGTH)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let snapshot = ctx.dll_mut().snapshots.open.get_mut(&key).ok_or(state("ハンドルの写しが無い"))?;
    let stepped = step(snapshot.processes.len(), snapshot.next, first);
    snapshot.next = stepped.next;
    let Some(process) = stepped.shown.and_then(|at| snapshot.processes.get(at)).cloned() else {
        return ctx.fail(WinError::NO_MORE_FILES, FALSE);
    };
    let bytes = match width {
        Width::Ansi => entry_bytes(&process),
        Width::Wide => wide_entry_bytes(&process, &wide(&process.name, ctx.core().code_page).ok_or(state("ANSI の名前を UTF-16 にできない"))?),
    };
    filled(ctx, entry, &bytes)
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 写しの最初の項目 ([`answer`])。位置を最初の後へ戻す @test(sake::guests toolhelp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn process_first(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Process32First", handle, entry, true, Width::Ansi)
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: 写しの次の項目 ([`answer`])。まだ読んでいない写しなら最初の項目 @test(sake::guests toolhelp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn process_next(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Process32Next", handle, entry, false, Width::Ansi)
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: [`process_first`] の PROCESSENTRY32W の版 @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn process_first_wide(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Process32FirstW", handle, entry, true, Width::Wide)
}

/// # 契約
/// - 拒む: [`answer`] の拒むもの
/// - 後: [`process_next`] の PROCESSENTRY32W の版 @test(sake::guests toolmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn process_next_wide(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, entry): (Handle, Va)) -> Result<Reply, End> {
    answer(ctx, "Process32NextW", handle, entry, false, Width::Wide)
}
