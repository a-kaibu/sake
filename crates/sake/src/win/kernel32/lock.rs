//! ファイルの範囲の錠と書き出し (kernel32 の LockFile・UnlockFile・FlushFileBuffers)。
//!
//! 錠は掛けたハンドルのもので、閉じるまで残る。同じファイルを開いた他のハンドルの読み書きは、錠とぶつかれば
//! ERROR_LOCK_VIOLATION で拒む (`file::transfer`)。ファイルの終わりより後ろにも掛けられる
//! (Windows 実機 guest/filelock.golden)。

use crate::end::End;
use crate::svc::files::{FileKey, Files, Hold, Span};
use crate::win::api::{Api, CURRENT_PROCESS, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::args::{DataLength, Number};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::{Kernel32, lockex, pipe};
use crate::win::{Reply, state};

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "LockFile", lock_file),
    api!(Kernel32, "UnlockFile", unlock_file),
    api!(Kernel32, "FlushFileBuffers", portable flush_file_buffers),
];

/// 錠と書き出しの相手になるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lockable {
    /// 開いているファイル。
    File(FileKey),
    /// NUL の装置 (錠はいつも成功し、何も残らない)。
    Null,
    /// 錠を掛けられないもの。
    Refused(WinError),
}

/// ハンドル `handle` の指す、錠の相手。
///
/// # 契約
/// - 拒む: 現在のスレッドの疑似ハンドル、コンソール・レジストリ・ウィンドウ ステーション・デスクトップ・ソケットのハンドル (Windows で測っていない) と、同期の読み書きの最中のファイルとパイプは `End`
/// - 後: 開いているファイルの鍵か NUL。パイプは ERROR_INVALID_FUNCTION、無いハンドル、現在のプロセスの疑似ハンドル、他のカーネルのオブジェクトは ERROR_INVALID_HANDLE @test(sake::guests filelock::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn lockable(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Lockable, End> {
    if handle == CURRENT_PROCESS {
        return Ok(Lockable::Refused(WinError::INVALID_HANDLE));
    }
    pseudo(api, handle)?;
    let (busy, target) = match ctx.core().handles.get(Handle(handle)) {
        Some(Object::File(key)) => (ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?.busy(), Lockable::File(key)),
        Some(Object::Null) => (false, Lockable::Null),
        Some(Object::Pipe(end)) => (ctx.dll().pipes.busy(end), Lockable::Refused(WinError::INVALID_FUNCTION)),
        Some(Object::ConsoleOutput(_)) => return Err(unsupported(api, Kernel32Case::LockConsole)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => return Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Some(Object::Socket(_)) => return Err(unsupported(api, Kernel32Case::SocketHandle)),
        Some(Object::Directory(_)) => return Err(unsupported(api, Kernel32Case::DirectoryHandle)),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => (false, Lockable::Refused(WinError::INVALID_HANDLE)),
    };
    if busy { Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite)) } else { Ok(target) }
}

/// 位置と長さの上下の 32 ビットずつの語 (下、上、下、上) を 64 ビットの組にする。
///
/// # 契約
/// - 後: 位置と長さ @kani(file_lock_words)
///
/// 篩型で絞らない: ビットの組み立ては Flux で追えない (docs/flux.md)
pub(super) fn wide([low, high, len, len_high]: [u32; 4]) -> (u64, u64) {
    (u64::from(high) << 32 | u64::from(low), u64::from(len_high) << 32 | u64::from(len))
}

/// 錠を `change` で変える (LockFile と UnlockFile)。
///
/// # 契約
/// - 拒む: [`lockable`] の拒むもの
/// - 後: NUL は TRUE、パイプは ERROR_INVALID_FUNCTION、他のファイルでないものは ERROR_INVALID_HANDLE、64 ビットをあふれる範囲は ERROR_INVALID_LOCK_RANGE、`change` が偽なら `refused` で FALSE。他は最後のエラーを変えずに TRUE @test(sake::guests filelock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
/// - 順序: ハンドル → 範囲 → 錠
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, [u32; 4], fn(&mut Files, FileKey, Span) -> bool, WinError) -> Result<Reply, End>)]
fn change_lock(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, words: [u32; 4], change: fn(&mut Files, FileKey, Span) -> bool, refused: WinError) -> Result<Reply, End> {
    let key = match lockable(ctx, api, handle)? {
        Lockable::File(key) => key,
        Lockable::Null => return Ok(Reply::Return(TRUE)),
        Lockable::Refused(error) => return ctx.fail(error, FALSE),
    };
    let (start, len) = wide(words);
    let Some(span) = Span::new(sake_geom::Span { start, len }) else { return ctx.fail(WinError::INVALID_LOCK_RANGE, FALSE) };
    if change(&mut ctx.parts().1.files, key, span) { Ok(Reply::Return(TRUE)) } else { ctx.fail(refused, FALSE) }
}

/// 排他の錠を掛ける (LockFile)。
///
/// # 契約
/// - 後: [`Files::lock`] の排他の錠を掛けたか @test(sake::guests filelock::the_default_host_matches_windows)
/// - 変える: files
#[flux_rs::spec(fn(&mut Files, FileKey, Span) -> bool)]
fn lock_alone(files: &mut Files, key: FileKey, span: Span) -> bool {
    files.lock(key, span, Hold::Exclusive)
}

/// # 契約
/// - 拒む: `change_lock` の拒むもの
/// - 後: 範囲に錠を掛けて TRUE。同じハンドルのものでも錠とぶつかれば ERROR_LOCK_VIOLATION で FALSE @test(sake::guests filelock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `change_lock` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number, Number, DataLength, DataLength)) -> Result<Reply, End>)]
fn lock_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, low, high, len, len_high): (Handle, Number, Number, DataLength, DataLength)) -> Result<Reply, End> {
    change_lock(ctx, "LockFile", handle.0, [low.0, high.0, len.0, len_high.0], lock_alone, WinError::LOCK_VIOLATION)
}

/// 錠を外し、その錠が外れるのを待っていたスレッドに掛ける。
///
/// # 契約
/// - 拒む: `change_lock` の拒むもの、または待つスレッドを起こせなければ `End`
/// - 後: 同じハンドルで掛けたちょうど同じ範囲の錠を (排他のものから) 一つ外し、掛けられるようになった待ちを掛けて TRUE。無ければ ERROR_NOT_LOCKED で FALSE @test(sake::guests filelock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 錠を外した後で待つスレッドを起こす途中で止まる
/// - 順序: 錠を外してから待ちに掛ける
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Number, Number, DataLength, DataLength)) -> Result<Reply, End>)]
fn unlock_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, low, high, len, len_high): (Handle, Number, Number, DataLength, DataLength)) -> Result<Reply, End> {
    let reply = change_lock(ctx, "UnlockFile", handle.0, [low.0, high.0, len.0, len_high.0], Files::unlock, WinError::NOT_LOCKED)?;
    let (dll, core, env) = ctx.parts();
    lockex::freed(dll, core, env)?;
    Ok(reply)
}

/// 書いた中身は WriteFile が終わる前に記憶域へ渡っているので、ファイルには書き出すものは残っていない。パイプの書く端は、書いたものが
/// 全て読まれるまで待つ。標準出力はホストがすぐに受け取る。
///
/// # 契約
/// - 拒む: 現在のスレッドの疑似ハンドル、レジストリのハンドル、同期の読み書きの最中のファイル、[`pipe::flush`] の拒むものは `End`
/// - 後: 書けるファイルと標準出力なら最後のエラーを変えずに TRUE、パイプの書く端は [`pipe::flush`] の答え。書けないファイルとパイプの読む端は ERROR_ACCESS_DENIED、NUL は ERROR_INVALID_FUNCTION、他は ERROR_INVALID_HANDLE で FALSE @test(sake::guests filelock::the_default_host_matches_windows) @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中か、待ちを始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn flush_file_buffers(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    const API: &str = "FlushFileBuffers";
    let object = ctx.core().handles.get(handle);
    if let Some(Object::Pipe(end)) = object {
        return pipe::flush(ctx, end);
    }
    let flushes = if let Some(Object::ConsoleOutput(_)) = object {
        Flushes::Written
    } else {
        match lockable(ctx, API, handle.0)? {
            Lockable::File(key) => {
                if ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?.writable() { Flushes::Written } else { Flushes::ReadOnly }
            }
            Lockable::Null => Flushes::Null,
            Lockable::Refused(error) => return ctx.fail(error, FALSE),
        }
    };
    match flush_refusal(flushes) {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}

/// FlushFileBuffers の、待たない相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flushes {
    /// 書けるファイルか、ホストがすぐに受け取る標準出力。
    Written,
    /// 書けないファイル。
    ReadOnly,
    /// NUL の装置。
    Null,
}

/// FlushFileBuffers の断るエラー。
///
/// # 契約
/// - 拒む: 書いたものの渡っている相手なら `None` (断らない)
/// - 後: 書けないファイルなら ERROR_ACCESS_DENIED、NUL なら ERROR_INVALID_FUNCTION @kani(file_flush_refusal) @test(sake::guests filelock::the_default_host_matches_windows) @test(sake::guests nuldevice::the_default_host_matches_windows)
const fn flush_refusal(flushes: Flushes) -> Option<WinError> {
    match flushes {
        Flushes::Written => None,
        Flushes::ReadOnly => Some(WinError::ACCESS_DENIED),
        Flushes::Null => Some(WinError::INVALID_FUNCTION),
    }
}

#[cfg(kani)]
mod proofs;
