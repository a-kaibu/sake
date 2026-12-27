//! 標準のハンドルとファイルの読み書き (kernel32 の GetStdHandle・ReadFile・WriteFile・SetEndOfFile)。
//!
//! SetEndOfFile (Windows 実機 guest/setend.golden): ファイルの長さを今の位置にする (縮めるか、0 で伸ばす)。位置は動かさず、
//! 成功しても最後のエラーは変えない。書けないハンドルは ERROR_ACCESS_DENIED、閉じたか無いハンドルは ERROR_INVALID_HANDLE で
//! FALSE。

use crate::win::leaf::Finished;
use crate::win::Answered;
use crate::win::kernel32::look::obstacle_at;
use crate::win::args::{DataLength, Number};
use crate::win::cases::Kernel32Case;
use kome::{
    Deadline, Interruptible, IoId, IoLinks, IoOutcome, WaitMode, WaitStart,
};

use crate::win::error::{INVALID_HANDLE_VALUE, Side, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::report::{Progress, Refusal, Report};
use crate::win::kernel32::needs;
use crate::win::{Direction, Outgoing, Pending, Reply, state};
use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::host::{Create, FileToken, HostPath, OpenHow, StorageError, Stream, Transfer};
use crate::svc::files::{self, FileKey, OpenFile, Opening, Share, Span, Usage};
use sake_cpu::exec::Access;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::{Kernel32, pipe};
use crate::win::kernel32::notice::{self, Area, finished};
use crate::win::kernel32::overlapped::{self, Status};
use crate::win::kernel32::pipe::{EndKey, Rights};
use crate::win::kernel32::mapping::{Cut, USER_MAPPED_FILE, cut, held, written};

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

/// 開いたファイル `open` を読む (`reading`) か書くことが許されているか。
///
/// # 契約
/// - 後: 開いたときに得た向きなら真 @test(sake::guests lfile::the_default_host_matches_windows)
const fn allows(open: &OpenFile, reading: bool) -> bool {
    if reading { open.readable() } else { open.writable() }
}

/// FILE_FLAG_OVERLAPPED のファイル `key` の、OVERLAPPED の無い読み書き。今の位置を持たないので拒む (guest/asyncio.golden の
/// leaves.no_overlapped)。
///
/// # 契約
/// - 拒む: ファイルの状態が無ければ内部の不変条件の違反、kome の失敗なら `End`
/// - 後: 許されない向きは ERROR_ACCESS_DENIED、読み込みの触れない受け取り先は [`WinError::of_buffer`]、他は ERROR_INVALID_PARAMETER で `report` の失敗の値 @test(sake::guests asyncio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地と長さはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, FileKey, (u32, u32), bool, Report) -> Result<Reply, End>)]
fn placeless(ctx: &mut Ctx<'_, '_, Kernel32>, key: FileKey, (buffer, len): (u32, u32), reading: bool, report: Report) -> Result<Reply, End> {
    let error = if !allows(ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?, reading) {
        WinError::ACCESS_DENIED
    } else if reading && let Err(fault) = abi::probe(ctx.process(), ctx.env(), Va::new(buffer), host_len(len), Access::Write).or_fault()? {
        WinError::of_buffer(fault, Side::Out)
    } else {
        WinError::INVALID_PARAMETER
    };
    refuse(ctx, "ReadFile", report, error)
}

/// 開いたファイル `key` を読む (`reading`) か書くことが許されていれば、記憶域の札と今の位置。
///
/// # 契約
/// - 拒む: 同じファイルへの同時の同期読み書きなら `End`。ファイルの状態が無ければ内部の不変条件の違反
/// - 後: 許されない向きは ERROR_ACCESS_DENIED で `report` の失敗の値の返事 @test(sake::guests lfile::the_default_host_matches_windows) @test(sake::guests setend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 位置は u64 の全ての値をとる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, FileKey, bool, Report) -> Result<Result<(FileToken, u64), Reply>, End>)]
fn granted(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, key: FileKey, reading: bool, report: Report) -> Result<Result<(FileToken, u64), Reply>, End> {
    let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
    if !allows(open, reading) {
        return refuse(ctx, api, report, WinError::ACCESS_DENIED).map(Err);
    }
    if open.busy() {
        return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
    }
    Ok(Ok((open.token(), open.position())))
}

/// エラー `error` で転送できないことを `report` の形で伝える。
///
/// # 契約
/// - 拒む: NTSTATUS の形で対応の無いエラーと、最後のエラーを書けないときは `End`
/// - 後: [`Report::refusal`] の通り @test(sake::guests lfile::the_default_host_matches_windows) @test(sake::guests ntio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn refuse(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, report: Report, error: WinError) -> Result<Reply, End> {
    match report.refusal(error).ok_or(unsupported(api, Kernel32Case::StatusOfError))? {
        Refusal::LastError(value) => ctx.fail(error, value),
        Refusal::Status(status) => Ok(Reply::Return(status)),
    }
}

/// 同期の読み書きの、向きごとに違う部分。
enum Request {
    Read { buffer: Va, len: u32 },
    Write { data: Vec<u8> },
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

/// 読み書きできるハンドルの指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    /// ファイル。
    File(FileKey),
    /// 標準出力か標準エラー。
    Stream(Stream),
    /// パイプの端 (向きは [`pipe::transfer`] が確かめる)。
    Pipe(EndKey),
    /// NUL の装置。
    Null,
}

/// ハンドルの指すもの `object` の、読む (`reading`) か書く先。
///
/// # 契約
/// - 拒む: コンソールの出力からの読み出しと、他の DLL のもの (レジストリのキー・デスクトップ・ウィンドウステーション・ソケット) は Windows で測っていない
/// - 後: ファイル、パイプの端、NUL、書くときの標準出力と標準エラー。他のものと無いハンドルは `None` (ERROR_INVALID_HANDLE) @kani(transfer_targets) @test(sake::guests stdio::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (取り出すだけ)
const fn channel(object: Option<Object>, reading: bool) -> Result<Option<Channel>, Kernel32Case> {
    match object {
        Some(Object::File(key)) => Ok(Some(Channel::File(key))),
        Some(Object::ConsoleOutput(_)) if reading => Err(Kernel32Case::ReadConsoleOutput),
        Some(Object::ConsoleOutput(stream)) => Ok(Some(Channel::Stream(stream))),
        Some(Object::Pipe(end)) => Ok(Some(Channel::Pipe(end))),
        Some(Object::Null) => Ok(Some(Channel::Null)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(Object::Directory(_)) => Err(Kernel32Case::DirectoryHandle),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => Ok(None),
    }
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
        return overlapped::transfer(ctx, api, [handle, buffer, len, count, given], buffer_access);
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
        given => match notice::begun(ctx, given)? {
            Ok(area) => Some(area),
            Err(reply) => return Ok(reply),
        },
    };
    let reading = buffer_access == Access::Write;
    match object {
        Some(Object::Pipe(end)) => pipe::transfer(ctx, end, reading, (Va::new(buffer), len), count, area),
        Some(Object::Null) => null_transfer(ctx, reading, (Va::new(buffer), len), count, area),
        _ => transfer(ctx, api, Asked { handle: Handle(handle), buffer: Va::new(buffer), len }, buffer_access, Report::Counted(count)),
    }
}

/// 同期の読み書きの頼み。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 読み書きするハンドル。
    pub handle: Handle,
    /// ゲストのバッファ。
    pub buffer: Va,
    /// 読み書きするバイト数。
    pub len: u32,
}

/// `NtReadFile` (`buffer_access` が書き込み) と `NtWriteFile` (読み出し)。結果は `block` の IO_STATUS_BLOCK と NTSTATUS。
///
/// # 契約
/// - 拒む: [`transfer`] の拒むもの
/// - 後: 書けない `block` は STATUS_ACCESS_VIOLATION で何もしない。他は [`transfer`] の答え (NTSTATUS の形) @test(sake::guests ntio::the_default_host_matches_windows) @test(sake::guests x64ntio::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`transfer`] の途中で止まる
pub(in crate::win) fn nt_transfer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, asked: Asked, buffer_access: Access, block: Va) -> Result<Reply, End> {
    let word = needs::word(ctx);
    let report = Report::Status(block, word);
    let size = host_len(word.len()).saturating_mul(2);
    if let Err(fault) = abi::probe(ctx.process(), ctx.env(), block, size, Access::Write).or_fault()? {
        return refuse(ctx, api, report, WinError::of_buffer(fault, Side::Out));
    }
    transfer(ctx, api, asked, buffer_access, report)
}

/// 開いたファイルの今の位置での同期の読み書き。`buffer_access` が書き込みなら読み、読み出しなら書く。結果は `report` の形で返す。
///
/// # 契約
/// - 拒む: コンソールの出力からの読み出し、パイプか NUL への `_lread`・`_lwrite`、同じファイルへの同時の同期読み書きなら `End`。ファイルかスレッドの状態が無いか、要求の前に終端が届けば内部の不変条件の違反
/// - 後: 無いハンドル (疑似ハンドルを含む)・ファイルでないハンドルは ERROR_INVALID_HANDLE、許されない向きは ERROR_ACCESS_DENIED、触れないバッファは [`WinError::of_buffer`]、他のハンドルの錠とぶつかる範囲は ERROR_LOCK_VIOLATION で失敗の値 (位置は動かさない)。長さ 0 なら 0 バイトの転送の値。他は待機を登録してから要求を出し、ファイルの要求を数えてスレッドを待たせる @test(short_transfers_are_continued_until_the_request_is_whole) @test(sake::guests lfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待機を登録した後で要求を出す途中で止まる
/// - 順序: ハンドルを確かめ、バッファと錠 (読み出しはバッファが先、書き込みは錠が先) を確かめてから待機を登録し、その後で要求を出す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Asked, Access, Report) -> Result<Reply, End>)]
pub fn transfer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, Asked { handle, buffer, len }: Asked, buffer_access: Access, report: Report) -> Result<Reply, End> {
    let reading = buffer_access == Access::Write;
    let Some(channel) = channel(ctx.core().handles.get(handle), reading).map_err(|case| unsupported(api, case))? else {
        return refuse(ctx, api, report, WinError::INVALID_HANDLE);
    };
    let (file, stream) = match channel {
        Channel::File(key) => (Some(key), None),
        Channel::Stream(stream) => (None, Some(stream)),
        Channel::Pipe(_) | Channel::Null => return Err(unsupported(api, Kernel32Case::HfileDevice)),
    };
    let file_state = match file {
        Some(key) if ctx.core().asyncs.contains_key(&key) => return placeless(ctx, key, (buffer.get(), len), reading, report),
        Some(key) => match granted(ctx, api, key, reading, report)? {
            Ok((token, position)) => Some((key, token, position)),
            Err(reply) => return Ok(reply),
        },
        None => None,
    };
    if len == 0 {
        if let Some((at, bytes)) = report.written(0)
            && let Err(reply) = ctx.write_or_raise(at, &bytes)?
        {
            return Ok(reply);
        }
        return Ok(Reply::Return(report.finished(0)));
    }
    let barred = file_state.is_some_and(|(key, _, offset)| ctx.core().files.barred(key, Span::within(sake_geom::Span { start: offset, len: u64::from(len) }), if reading { Usage::Read } else { Usage::Write }));
    // 読み出しは、カーネルが要求を受け付ける前にバッファの全体を確かめてから、錠を見る。書き込みは錠を見てから中身を読む
    // (guest/filelock.golden の nobuffer)。
    let request = if reading {
        if let Err(fault) = abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()? {
            return refuse(ctx, api, report, WinError::of_buffer(fault, Side::Out));
        }
        if barred {
            if let Some((at, bytes)) = report.written_on_failure(WinError::LOCK_VIOLATION, true)
                && let Err(reply) = ctx.write_or_raise(at, &bytes)?
            {
                return Ok(reply);
            }
            return refuse(ctx, api, report, WinError::LOCK_VIOLATION);
        }
        Request::Read { buffer, len }
    } else {
        if barred {
            return refuse(ctx, api, report, WinError::LOCK_VIOLATION);
        }
        let data = match abi::read_vec(ctx.process(), ctx.env(), buffer, host_len(len)).or_fault()? {
            Ok(data) => data,
            Err(fault) => return refuse(ctx, api, report, WinError::of_buffer(fault, Side::In)),
        };
        Request::Write { data }
    };
    let (outgoing, direction) = match (request, file_state, stream) {
        (Request::Read { buffer, len }, Some((_, token, offset)), _) => {
            (Outgoing::Storage(Transfer::Read { file: token, offset, len }), Direction::Read { buffer })
        }
        (Request::Write { data }, Some((key, token, offset)), _) => {
            (Outgoing::Storage(writing(ctx, (key, token), offset, data)?), Direction::Write)
        }
        (Request::Write { data }, None, Some(stream)) => (Outgoing::Console { stream, data }, Direction::Write),
        (Request::Read { .. } | Request::Write { .. }, None, _) => return Err(state("転送先の無い要求")),
    };
    let file = file_state.map(|(key, _, _)| key);
    let Some(io) = issue(ctx, outgoing, file)? else { return refuse(ctx, api, report, WinError::NO_SYSTEM_RESOURCES) };
    Ok(Reply::Block(Pending::Transfer { io, direction, file, progress: Progress { done: 0, report }, error: None, fault: None, settled: false }))
}

/// 中身 `data` をファイルの `offset` へ書く転送。同じファイルの写像には、要求を出す前に見せる。
///
/// # 契約
/// - 拒む: 写像の見え方へ書けなければ `End`
/// - 後: 写像の見え方に `data` が見え、返した転送を出せばファイルへ同じ中身を書く @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写像へ書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (移すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (FileKey, FileToken), u64, Vec<u8>) -> Result<Transfer, End>)]
pub(super) fn writing(ctx: &mut Ctx<'_, '_, Kernel32>, (key, token): (FileKey, FileToken), offset: u64, data: Vec<u8>) -> Result<Transfer, End> {
    let data = crate::host::Payload::new(data);
    written(ctx, key, offset, &data)?;
    Ok(Transfer::Write { file: token, offset, data })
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
    let notice = match notice::placed(ctx, area, reading)? {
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

/// 同期の読み書き `outgoing` を出し、呼び出し元のスレッドをその終端の待ちにする (ReadFile・WriteFile と初期化ファイルの読み込み)。
///
/// # 契約
/// - 拒む: スレッドの状態が無い、終端の通知が要求の前に届いている、または kome の失敗なら `End`
/// - 後: kome の要求か待機を作れなければ何も出さずに `None`。そうでなければ待機を登録してから要求を出し、ファイル `file` を転送中にし、要求をスレッドの待ちに結んで `Some` @test(short_transfers_are_continued_until_the_request_is_whole)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 要求を作った後で待機か発行の途中で止まる
/// - 順序: 待機を登録してから要求を出す @test(short_transfers_are_continued_until_the_request_is_whole)
///
/// 篩型で絞らない: 要求はどの値でも (kome へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, Outgoing, Option<FileKey>) -> Result<Option<IoId>, End>)]
pub(in crate::win) fn issue<D: DllState>(ctx: &mut Ctx<'_, '_, D>, outgoing: Outgoing, file: Option<FileKey>) -> Result<Option<IoId>, End> {
    let (process, thread) = (ctx.process(), ctx.thread());
    let io_done = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.io_done;
    let Ok(io) = or_limit(ctx.env().kernel.prepare_io(process, IoLinks::NONE.with_notify(io_done)))? else { return Ok(None) };
    // 待機を先に登録する。登録できなければ、要求はまだ出していないので取り下げられる。
    match or_limit(ctx.env().kernel.wait(thread, &[io_done], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {}
        Ok(WaitStart::Done(_)) => return Err(state("終端の通知が要求の前に届いている")),
        Err(_) => {
            ctx.env().kernel.release_io(io)?;
            return Ok(None);
        }
    }
    ctx.env().send(io, outgoing);
    ctx.env().kernel.issue_io(io)?;
    if let Some(key) = file {
        ctx.parts().1.files.begin(key);
    }
    ctx.parts().1.transfers.insert(io, thread);
    Ok(Some(io))
}

/// ファイル全体の読み込みを始めた結果 ([`read_whole`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// ファイルが無い。
    Missing,
    /// 空のファイル (開いて閉じた)。
    Empty,
    /// 読み込みを出してスレッドを止めた: 要求と、開いたままのファイル。
    Reading(IoId, FileKey),
}

/// ファイル全体の読み込みを始められない理由。Windows で測ったかは、呼び出し元の API ごとに違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unstarted {
    /// 途中のディレクトリが無い。
    NoDirectory,
    /// 無いの他の理由で開けない (ディレクトリ、アクセスの拒否)。
    Unopenable,
    /// 開いているファイルと共有できないか、範囲に錠がある。
    Shared,
    /// 4 GiB を超える。
    TooLarge,
    /// kome の要求か待機を作れない。
    NoResources,
}

/// ファイル全体を読むあいだの、ほかの書き手の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writers {
    /// 書くために開いているものとも並べる (初期化ファイル・ファイルのフォント・実行中に読み込む DLL・動画など。Windows の共有の条件は測っていない)。
    Allowed,
    /// 書くために開いているものとは並べない (ファイルのカーソル、guest/curfile.golden の write_open)。
    Refused,
}

/// 道筋 `path` のファイルを読むために開き、空でなければ全体の読み込みを出して呼び出し元のスレッドを止める
/// (初期化ファイル、ファイルのフォントとカーソル)。読み終えたらスレッドの待ちの [`Pending::Whole`] で答える。
///
/// # 契約
/// - 拒む: スレッドの状態が無い、または kome の失敗なら `End`
/// - 後: 無いファイルは `Missing`、途中のディレクトリが無ければ `NoDirectory`、空のファイルは閉じて `Empty`。開けない・共有できない・4 GiB を超える・要求を作れないなら
///   開いたものを閉じて `Unstarted`。他はファイルの表に入れて (読むことと、`writers` に従って書くことを許す共有で) 全体の読み込みを出し `Reading` @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる (ホストのファイルはプロセスの終わりに閉じる)
/// - 順序: ファイルの表に入れてから読み込みを出す @test(sake::guests profile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 道筋はどの値でも (記憶域へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, &HostPath, Writers) -> Result<Result<Started, Unstarted>, End>)]
pub fn read_whole<D: DllState>(ctx: &mut Ctx<'_, '_, D>, path: &HostPath, writers: Writers) -> Result<Result<Started, Unstarted>, End> {
    let opened = match ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => opened,
        Err(StorageError::NotFound) => return Ok(Ok(Started::Missing)),
        Err(StorageError::PathNotFound) => return Ok(Err(Unstarted::NoDirectory)),
        Err(StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed) => return Ok(Err(Unstarted::Unopenable)),
    };
    let opening = Opening { access: files::Access::READ, share: Share { read: true, write: writers == Writers::Allowed, delete: false }, vanishes: false };
    let folded = path.folded();
    if obstacle_at(ctx, &folded, opening).is_some() || ctx.core().files.locked(&folded, Span::within(sake_geom::Span { start: 0, len: opened.len }), Usage::Read) {
        ctx.env().host.close(opened.file);
        return Ok(Err(Unstarted::Shared));
    }
    let Ok(len) = u32::try_from(opened.len) else {
        ctx.env().host.close(opened.file);
        return Ok(Err(Unstarted::TooLarge));
    };
    if len == 0 {
        ctx.env().host.close(opened.file);
        return Ok(Ok(Started::Empty));
    }
    let key = ctx.parts().1.files.insert(opened.file, folded, opening, opened.len);
    let outgoing = Outgoing::Storage(Transfer::Read { file: opened.file, offset: 0, len });
    let Some(io) = issue(ctx, outgoing, Some(key))? else {
        let (_, core, env) = ctx.parts();
        core.files.finish_reading(key, 0, env.host);
        return Ok(Err(Unstarted::NoResources));
    };
    Ok(Ok(Started::Reading(io, key)))
}

/// 全体を読んだ要求の終端 `outcome` と中身 `data` から、読んだバイトを取り出す。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない転送量か転送量より短い中身なら `End`
/// - 後: 失敗か取消の終端、またはファイルの表の長さと違う転送量 (読む途中で変わった) なら `None`。他は読んだバイト @test(sake::guests profile::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (切り出すだけ)
pub fn whole_bytes(outcome: IoOutcome, expected: u64, data: &[u8]) -> Result<Option<&[u8]>, End> {
    let IoOutcome::Done { transferred } = outcome else { return Ok(None) };
    let whole = data.get(..host_len(u32::try_from(transferred).map_err(|_| state("32 ビットに収まらない転送量"))?)).ok_or(state("転送量より短い内容"))?;
    Ok((transferred == expected).then_some(whole))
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

#[cfg(kani)]
mod proofs;
