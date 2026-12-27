//! 標準のハンドルとファイルの読み書き (kernel32 の GetStdHandle・ReadFile・WriteFile・SetEndOfFile)。
//!
//! SetEndOfFile (Windows 実機 guest/setend.golden): ファイルの長さを今の位置にする (縮めるか、0 で伸ばす)。位置は動かさず、
//! 成功しても最後のエラーは変えない。書けないハンドルは ERROR_ACCESS_DENIED、閉じたか無いハンドルは ERROR_INVALID_HANDLE で
//! FALSE。

#[cfg(kani)]
mod proofs;

use sake::win::leaf::Finished;
use sake::win::{Answered, Direction, Outgoing, Pending, Reply, abi, state};
use sake::win::args::{DataLength, Number};
use sake::win::cases::Kernel32Case;
use sake::win::error::{INVALID_HANDLE_VALUE, Side, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::report::{Progress, Report};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::host::Transfer;
use sake_cpu::exec::Access;
use sake::win::ctx::{Ctx, DllState};
use sake::win::kernel32::Kernel32;
use crate::notice::Area;
use sake::win::kernel32::notice::finished;
use sake::win::kernel32::overlapped::Status;
use sake::win::kernel32::pipe::Rights;
use crate::mapping::backed::{Cut, USER_MAPPED_FILE, cut};
use sake::win::kernel32::mapping::held;
use sake::win::kernel32::file::{Asked, granted, issue, refuse, transfer, whole_bytes};

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetStdHandle", portable get_std_handle),
    api!(Kernel32, "SetStdHandle", portable set_std_handle),
    api!(Kernel32, "ReadFile", read_file),
    api!(Kernel32, "WriteFile", write_file),
    api!(Kernel32, "SetEndOfFile", portable set_end_of_file),
];

const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;

const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;

const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;

/// 標準の入力・出力・エラーのハンドル。他の番号なら ERROR_INVALID_HANDLE で INVALID_HANDLE_VALUE。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number,)) -> Result<Reply, End>)]
fn get_std_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (which,): (Number,)) -> Result<Reply, End> {
    match std_slot(which.0).and_then(|slot| ctx.dll().std_handles.get(slot)) {
        Some(handle) => Ok(Reply::Return(handle.0)),
        None => ctx.fail(WinError::INVALID_HANDLE, INVALID_HANDLE_VALUE),
    }
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 標準の入力・出力・エラーのハンドルを、確かめずに `handle` にして TRUE (最後のエラーは変えない)。他の番号なら ERROR_INVALID_HANDLE で FALSE @test(sake::guests pipe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Handle)) -> Result<Reply, End>)]
fn set_std_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (which, handle): (Number, Handle)) -> Result<Reply, End> {
    match std_slot(which.0).and_then(|slot| ctx.dll_mut().std_handles.get_mut(slot)) {
        Some(slot) => {
            *slot = handle;
            Ok(Reply::Return(TRUE))
        }
        None => ctx.fail(WinError::INVALID_HANDLE, FALSE),
    }
}

/// 標準の入力・出力・エラーの順に並んだハンドルの中の、番号 `which` のものの順番。
///
/// # 契約
/// - 拒む: 三つの番号の他は `None`
/// - 後: STD_INPUT_HANDLE・STD_OUTPUT_HANDLE・STD_ERROR_HANDLE が 0・1・2 @kani(standard_handles_are_kept_apart) @test(sake::guests pipe::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> Option<usize{at: at < 3}>)]
const fn std_slot(which: u32) -> Option<usize> {
    match which {
        STD_INPUT_HANDLE => Some(0),
        STD_OUTPUT_HANDLE => Some(1),
        STD_ERROR_HANDLE => Some(2),
        _ => None,
    }
}

/// # 契約
/// - 拒む: [`resize`] の拒むもの
/// - 後: 無いハンドル (疑似ハンドルを含む) は ERROR_INVALID_HANDLE、書けないハンドルは ERROR_ACCESS_DENIED、写像の残るファイルをその大きさより縮めるなら ERROR_USER_MAPPED_FILE で FALSE。他は長さを今の位置にする要求を出してスレッドを待たせ、済めば位置を変えず最後のエラーも変えずに TRUE @test(sake::guests setend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待機を登録した後で要求を出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn set_end_of_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    resize(ctx, "SetEndOfFile", handle.0, Report::Flag)
}

/// ファイルの長さを今の位置にする (SetEndOfFile と、長さ 0 の `_lwrite`)。結果は `report` の形で返す。
///
/// # 契約
/// - 拒む: ファイルでないカーネルのオブジェクトかコンソールかレジストリのハンドル (Windows で測っていない)、同じファイルへの同時の同期読み書き、写像の残るファイルを写像より長い所まで縮めることなら `End`。ファイルかスレッドの状態が無いか、要求の前に終端が届けば内部の不変条件の違反
/// - 後: 無いハンドル (疑似ハンドルを含む) は ERROR_INVALID_HANDLE、書けないハンドルは ERROR_ACCESS_DENIED、写像の残るファイルをその大きさより縮めるなら ERROR_USER_MAPPED_FILE で失敗の値。他は長さを今の位置にする要求を出してスレッドを待たせ、済めば位置も最後のエラーも変えずに 0 バイトの転送の値 @test(sake::guests setend::the_default_host_matches_windows) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待機を登録した後で要求を出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Report) -> Result<Reply, End>)]
pub fn resize(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32, report: Report) -> Result<Reply, End> {
    let object = match object_of(ctx, handle, report)? {
        Ok(object) => object,
        Err(reply) => return Ok(reply),
    };
    let key = match object {
        Object::File(key) => key,
        Object::Null => return refuse(ctx, "SetEndOfFile", report, WinError::INVALID_FUNCTION),
        Object::Pipe(end) => {
            if ctx.dll().pipes.busy(end) {
                return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
            }
            let pipes = &ctx.dll().pipes;
            let error = if pipes.rights(end)?.has(Rights::WRITE) {
                let (_, held) = pipes.extent(end).ok_or(state("ハンドルの指すパイプの端が無い"))?;
                match held {
                    Ok(_) => WinError::INVALID_PARAMETER,
                    Err(error) => error,
                }
            } else {
                WinError::ACCESS_DENIED
            };
            return refuse(ctx, api, report, error);
        }
        Object::ConsoleOutput(_) => return Err(unsupported(api, Kernel32Case::ResizeConsole)),
        Object::Directory(_) => return Err(unsupported(api, Kernel32Case::DirectoryHandle)),
        Object::Key(..) | Object::Desktop | Object::Station => return Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) => {
            return Err(unsupported(api, Kernel32Case::ResizeKernelObject));
        }
    };
    let (token, len) = match granted(ctx, api, key, false, report)? {
        Ok(granted) => granted,
        Err(reply) => return Ok(reply),
    };
    let path = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?.path().clone();
    let size = ctx.core().files.length(key).ok_or(state("開いたファイルの長さが無い"))?;
    match cut(held(ctx, &path), size, len) {
        Cut::Free => {}
        Cut::Refused => return refuse(ctx, api, report, USER_MAPPED_FILE),
        Cut::Unmeasured => return Err(unsupported(api, Kernel32Case::CutBehindMapping)),
    }
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Resize { file: token, len }), Some(key))? else {
        return refuse(ctx, api, report, WinError::NO_SYSTEM_RESOURCES);
    };
    let direction = Direction::Resize { len };
    Ok(Reply::Block(Pending::Transfer { io, direction, file: Some(key), progress: Progress { done: 0, report }, error: None, fault: None, settled: false }))
}

/// 読み書きするハンドル `handle` の指すもの。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: 無いハンドル (疑似ハンドルを含む) は ERROR_INVALID_HANDLE で `report` の失敗の値の返事 @test(sake::guests lfile::the_default_host_matches_windows) @test(sake::guests setend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Report) -> Result<Result<Object, Reply>, End>)]
fn object_of(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32, report: Report) -> Result<Result<Object, Reply>, End> {
    match ctx.core().handles.get(Handle(handle)) {
        Some(object) => Ok(Ok(object)),
        None => refuse(ctx, "SetEndOfFile", report, WinError::INVALID_HANDLE).map(Err),
    }
}

/// 読み出しの要求を出してスレッドを待たせる答え (他は `transfer` の答え)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn read_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, overlapped): (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    overlapped_transfer(ctx, "ReadFile", [handle.0, buffer.get(), len.0, count.get(), overlapped.get()], Access::Write)
}

/// 書き込みの要求を出してスレッドを待たせる答え (他は `transfer` の答え)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn write_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, overlapped): (Handle, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    overlapped_transfer(ctx, "WriteFile", [handle.0, buffer.get(), len.0, count.get(), overlapped.get()], Access::Read)
}

/// `ReadFile` (`buffer_access` が書き込み) と `WriteFile` (読み出し)。
///
/// # 契約
/// - 拒む: [`overlapped::transfer`]・[`pipe::transfer`]・[`transfer`] の拒むもの
/// - 後: パイプは [`pipe::transfer`]、NUL は [`null_transfer`]、他に OVERLAPPED を渡せば [`overlapped::transfer`] の答え。他は転送量を (書き先があれば) 0 にしてから [`transfer`] の答え (転送量を番地へ書いて真偽を返す)。転送量を書けなければ例外 @test(short_transfers_are_continued_until_the_request_is_whole) @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送量を 0 にした後で [`transfer`] が止まる
/// - 順序: 転送量を 0 にしてから [`transfer`]
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 5], Access) -> Result<Reply, End>)]
fn overlapped_transfer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, [handle, buffer, len, count, given]: [u32; 5], buffer_access: Access) -> Result<Reply, End> {
    let object = ctx.core().handles.get(Handle(handle));
    if given != 0 && !matches!(object, Some(Object::Pipe(_) | Object::Null)) {
        return crate::overlapped::transfer(ctx, api, [handle, buffer, len, count, given], buffer_access);
    }
    // 転送量は、要求を出す前に呼び出し元のスレッドの中で 0 にする。
    let count = Va::new(count);
    if count.get() != 0
        && let Err(reply) = ctx.write_or_raise(count, &0u32.to_le_bytes())?
    {
        return Ok(reply);
    }
    let area = match given {
        0 => None,
        given => match crate::notice::begun(ctx, given)? {
            Ok(area) => Some(area),
            Err(reply) => return Ok(reply),
        },
    };
    let reading = buffer_access == Access::Write;
    match object {
        Some(Object::Pipe(end)) => crate::pipe::transfer(ctx, end, reading, (Va::new(buffer), len), count, area),
        Some(Object::Null) => null_transfer(ctx, reading, (Va::new(buffer), len), count, area),
        _ => transfer(ctx, api, Asked { handle: Handle(handle), buffer: Va::new(buffer), len }, buffer_access, Report::Counted(count)),
    }
}

/// 読む先のバッファの全体に書けないときの最後のエラー。
///
/// # 契約
/// - 拒む: ゲストの誤りでない失敗なら `End`
/// - 後: 長さ 0 (番地を見ない) か全体に書けるなら `None`、他は触れない理由の誤り @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を確かめる途中で止まる
///
/// 篩型で絞らない: 番地と長さはゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Option<WinError>, End>)]
fn unwritable(ctx: &mut Ctx<'_, '_, Kernel32>, buffer: Va, len: u32) -> Result<Option<WinError>, End> {
    if len == 0 {
        return Ok(None);
    }
    Ok(abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()?.err().map(|fault| WinError::of_buffer(fault, Side::Out)))
}

/// NUL の装置の読み書き。
///
/// # 契約
/// - 拒む: [`notice::placed`] の拒むもの
/// - 後: 読み出しは、バッファに触れなければ ERROR_NOACCESS、OVERLAPPED があれば長さ 0 でも ERROR_HANDLE_EOF で FALSE、無ければ 0 バイトで TRUE。書き込みは、中身に触れずに全てを書いたことにして TRUE。どちらも位置を動かさない @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書く途中で止まる
///
/// 篩型で絞らない: 番地と長さはゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, bool, (Va, u32), Va, Option<Area>) -> Result<Reply, End>)]
fn null_transfer(ctx: &mut Ctx<'_, '_, Kernel32>, reading: bool, (buffer, len): (Va, u32), count: Va, area: Option<Area>) -> Result<Reply, End> {
    if reading && let Some(error) = unwritable(ctx, buffer, len)? {
        return ctx.fail(error, FALSE);
    }
    let notice = match crate::notice::placed(ctx, area, reading)? {
        Ok(notice) => notice,
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading {
        return finished(ctx, notice, if notice.is_some() { Status::EndOfFile } else { Status::Success }, 0);
    }
    if count.get() != 0
        && let Err(reply) = ctx.write_or_raise(count, &len.to_le_bytes())?
    {
        return Ok(reply);
    }
    finished(ctx, notice, Status::Success, len)
}

/// 葉の DLL が [`read_whole`] で出した読み込みの終端に答える: 読んだバイトで `answer` を呼び、答えてからファイルを閉じる。
/// 失敗か取消の終端と、読む途中で変わったファイルは `changed`。
///
/// # 契約
/// - 拒む: ファイルの表に無いファイル (`unlisted`) と `whole_bytes` の拒む終端は `End`、他は `answer` の拒むもの
/// - 後: `answer` の答え @test(sake::guests sigquery::the_default_host_matches_windows) @test(sake::guests verother::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `answer` の途中で止まる
/// - 順序: 答えてからファイルを閉じる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
pub fn answer_whole<D: DllState>(
    ctx: &mut Ctx<'_, '_, D>,
    Finished { file, outcome, data, .. }: Finished<'_>,
    (unlisted, changed): (End, End),
    answer: impl FnOnce(&mut Ctx<'_, '_, D>, &[u8]) -> Result<Answered, End>,
) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(unlisted)?;
    let Some(bytes) = whole_bytes(outcome, expected, data)? else { return Err(changed) };
    let answered = answer(ctx, bytes)?;
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(answered)
}
