//! 標準のハンドルとファイルの読み書き (kernel32 の GetStdHandle・ReadFile・WriteFile・SetEndOfFile)。
//!
//! SetEndOfFile (Windows 実機 guest/setend.golden): ファイルの長さを今の位置にする (縮めるか、0 で伸ばす)。位置は動かさず、
//! 成功しても最後のエラーは変えない。書けないハンドルは ERROR_ACCESS_DENIED、閉じたか無いハンドルは ERROR_INVALID_HANDLE で
//! FALSE。

use crate::win::cases::Kernel32Case;
use kome::{
    Deadline, Interruptible, IoId, IoLinks, IoOutcome, WaitMode, WaitStart,
};

use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::{Direction, Outgoing, Overlapped, Pending, Reply, state};
use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::host::{Create, FileToken, HostPath, OpenHow, StorageError, Stream, Transfer};
use crate::svc::files::{FileKey, Share, Span, Usage};
use sake_cpu::exec::Access;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::{Kernel32, pipe};
use crate::win::kernel32::overlapped::{self, Area, Start, Status};
use crate::win::kernel32::pipe::PipeEnd;
use crate::win::kernel32::pipe::duct::Side;
use crate::win::kernel32::mapping::{Cut, USER_MAPPED_FILE, cut, held, written};

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetStdHandle", get_std_handle),
    api!(Kernel32, "SetStdHandle", set_std_handle),
    api!(Kernel32, "ReadFile", read_file),
    api!(Kernel32, "WriteFile", write_file),
    api!(Kernel32, "SetEndOfFile", set_end_of_file),
];

const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 標準の入力・出力・エラーのハンドル。他の番号なら ERROR_INVALID_HANDLE で INVALID_HANDLE_VALUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_std_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (which,): (u32,)) -> Result<Reply, End> {
    match std_slot(which).and_then(|slot| ctx.dll().std_handles.get(slot)) {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn set_std_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (which, handle): (u32, u32)) -> Result<Reply, End> {
    match std_slot(which).and_then(|slot| ctx.dll_mut().std_handles.get_mut(slot)) {
        Some(slot) => {
            *slot = Handle(handle);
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
/// - 拒む: ファイルでないカーネルのオブジェクトかコンソールかレジストリのハンドル (Windows で測っていない)、同じファイルへの同時の同期読み書き、写像の残るファイルを写像より長い所まで縮めることなら `End`。ファイルかスレッドの状態が無いか、要求の前に終端が届けば内部の不変条件の違反
/// - 後: 無いハンドル (疑似ハンドルを含む) は ERROR_INVALID_HANDLE、書けないハンドルは ERROR_ACCESS_DENIED、写像の残るファイルをその大きさより縮めるなら ERROR_USER_MAPPED_FILE で FALSE。他は長さを今の位置にする要求を出してスレッドを待たせ、済めば位置を変えず最後のエラーも変えずに TRUE @test(sake::guests setend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待機を登録した後で要求を出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_end_of_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    const API: &str = "SetEndOfFile";
    let Some(object) = ctx.core().handles.get(Handle(handle)) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    let key = match object {
        Object::File(key) => key,
        Object::Null => return ctx.fail(WinError::INVALID_FUNCTION, FALSE),
        Object::Pipe(end) => {
            if ctx.dll().pipes.busy(end) {
                return Err(unsupported(API, Kernel32Case::ConcurrentSyncReadWrite));
            }
            return ctx.fail(match end.side {
                Side::Read => WinError::ACCESS_DENIED,
                Side::Write => WinError::INVALID_PARAMETER,
            }, FALSE);
        }
        Object::ConsoleOutput(_) => return Err(unsupported(API, Kernel32Case::ResizeConsole)),
        Object::Key(..) | Object::Desktop | Object::Station => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
        Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) => {
            return Err(unsupported(API, Kernel32Case::ResizeKernelObject));
        }
    };
    let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
    if !open.writable() {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if open.busy() {
        return Err(unsupported(API, Kernel32Case::ConcurrentSyncReadWrite));
    }
    let (token, len, path) = (open.token(), open.position(), open.path().clone());
    let size = ctx.core().files.length(key).ok_or(state("開いたファイルの長さが無い"))?;
    match cut(held(ctx, &path), size, len) {
        Cut::Free => {}
        Cut::Refused => return ctx.fail(USER_MAPPED_FILE, FALSE),
        Cut::Unmeasured => return Err(unsupported(API, Kernel32Case::CutBehindMapping)),
    }
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Resize { file: token, len }), Some(key))? else {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE);
    };
    let direction = Direction::Resize { len };
    Ok(Reply::Block(Pending::Transfer { io, direction, file: Some(key), count: None, overlapped: None, error: None, fault: None, settled: false }))
}

/// 同期の読み書きの、向きごとに違う部分。
enum Request {
    Read { buffer: Va, len: u32 },
    Write { data: Vec<u8> },
}

/// # 契約
/// - 拒む: `transfer` の拒むもの
/// - 後: 読み出しの要求を出してスレッドを待たせる答え (他は `transfer` の答え)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `transfer` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn read_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, overlapped): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    transfer(ctx, "ReadFile", [handle, buffer, len, count, overlapped], Access::Write)
}

/// # 契約
/// - 拒む: `transfer` の拒むもの
/// - 後: 書き込みの要求を出してスレッドを待たせる答え (他は `transfer` の答え)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `transfer` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn write_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, buffer, len, count, overlapped): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    transfer(ctx, "WriteFile", [handle, buffer, len, count, overlapped], Access::Read)
}

/// 読み書きできるハンドルの指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Channel {
    /// ファイル。
    File(FileKey),
    /// 標準出力か標準エラー。
    Stream(Stream),
    /// パイプの端 (向きは [`pipe::transfer`] が確かめる)。
    Pipe(PipeEnd),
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
#[flux_rs::spec(fn(Option<Object>, bool) -> Result<Option<Channel>, Kernel32Case>)]
const fn channel(object: Option<Object>, reading: bool) -> Result<Option<Channel>, Kernel32Case> {
    match object {
        Some(Object::File(key)) => Ok(Some(Channel::File(key))),
        Some(Object::ConsoleOutput(_)) if reading => Err(Kernel32Case::ReadConsoleOutput),
        Some(Object::ConsoleOutput(stream)) => Ok(Some(Channel::Stream(stream))),
        Some(Object::Pipe(end)) => Ok(Some(Channel::Pipe(end))),
        Some(Object::Null) => Ok(Some(Channel::Null)),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => Err(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => Err(Kernel32Case::SocketHandle),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_)) | None => Ok(None),
    }
}

/// `ReadFile` (`buffer_access` が書き込み) と `WriteFile` (読み出し)。
///
/// # 契約
/// - 拒む: 転送量の出力先も OVERLAPPED も無い、コンソールの出力からの読み出し、同じファイルへの同時の同期読み書きなら `End`。ファイルかスレッドの状態が無いか、要求の前に終端が届けば内部の不変条件の違反
/// - 後: 転送量を 0 に、OVERLAPPED の Internal を STATUS_PENDING にしてから、無いハンドル (疑似ハンドルを含む)・ファイルでないハンドルは ERROR_INVALID_HANDLE、許されない向きは ERROR_ACCESS_DENIED、触れないバッファは ERROR_NOACCESS (ファイルへ書くなら ERROR_INVALID_USER_BUFFER)、OVERLAPPED のイベントでないイベントは ERROR_INVALID_HANDLE、扱えない位置は ERROR_INVALID_PARAMETER、他のハンドルの錠とぶつかる範囲は ERROR_LOCK_VIOLATION (位置は始まりへ動く) で FALSE。長さ 0 なら TRUE。始まりは OVERLAPPED の位置、無ければ今の位置。他は待機を登録してから要求を出し、ファイルの要求を数えてスレッドを待たせる。パイプは [`pipe::transfer`]、NUL は [`null_transfer`] @test(sake::guests overlap::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送量を 0 にした後で拒むか、待機を登録した後で要求を出す途中で止まる
/// - 順序: 転送量 → OVERLAPPED → ハンドルと向き → 読む先のバッファ → イベント → 位置 → 錠 → 書く中身を確かめてから待機を登録し、その後で要求を出す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 5], Access) -> Result<Reply, End>)]
fn transfer(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    api: &'static str,
    [handle, buffer, len, count, overlapped]: [u32; 5],
    buffer_access: Access,
) -> Result<Reply, End> {
    let reading = buffer_access == Access::Write;
    if count == 0 && overlapped == 0 {
        return Err(unsupported(api, Kernel32Case::NoOverlappedNoCountOut));
    }
    let (count, area) = match outputs(ctx, count, overlapped)? {
        Ok(outputs) => outputs,
        Err(reply) => return Ok(reply),
    };
    let Some(channel) = channel(ctx.core().handles.get(Handle(handle)), reading).map_err(|case| unsupported(api, case))? else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    let buffer = Va::new(buffer);
    let target = match channel {
        Channel::Pipe(end) => return pipe::transfer(ctx, end, reading, (buffer, len), count, area),
        Channel::Null => return null_transfer(ctx, api, reading, (buffer, len), count, area),
        Channel::Stream(stream) => Target::Stream(stream),
        Channel::File(key) => {
            let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
            let allowed = if reading { open.readable() } else { open.writable() };
            if !allowed {
                return ctx.fail(WinError::ACCESS_DENIED, FALSE);
            }
            if open.busy() {
                return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
            }
            Target::File { key, token: open.token(), position: open.position() }
        }
    };
    // 読み出しは、カーネルが要求を受け付ける前にバッファの全体を確かめてから、イベントと錠を見る。書き込みは錠を見てから中身を読む
    // (guest/filelock.golden の nobuffer と guest/overlapedge.golden)。
    if reading && let Some(error) = unwritable(ctx, buffer, len)? {
        return ctx.fail(error, FALSE);
    }
    let placed = match overlapped::placed(ctx, api, area, reading)? {
        Ok(placed) => placed,
        Err(error) => return ctx.fail(error, FALSE),
    };
    let notice = placed.map(|(notice, _)| notice);
    let offset = match (target, placed) {
        (Target::File { position, .. }, None | Some((_, Start::Here))) => position,
        (Target::File { .. }, Some((_, Start::At(at)))) => at,
        (Target::File { key, .. }, Some((_, Start::End))) => ctx.core().files.length(key).ok_or(state("開いたファイルの長さが無い"))?,
        (Target::Stream(_), None | Some(_)) => 0,
    };
    if notice.is_some() && !overlapped::fits(offset, len) {
        // 読み出しはファイルに届いてから断られるので、結果が残る。
        if reading
            && let Some(notice) = notice
            && let Err(reply) = overlapped::settled(ctx, notice, Status::InvalidParameter, 0)?
        {
            return Ok(reply);
        }
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if len == 0 {
        return overlapped::finished(ctx, notice, Status::Success, 0);
    }
    if let Target::File { key, .. } = target
        && ctx.core().files.barred(key, Span::within(offset, u64::from(len)), if reading { Usage::Read } else { Usage::Write })
    {
        ctx.parts().1.files.seek(key, offset);
        return if reading { overlapped::finished(ctx, notice, Status::FileLockConflict, 0) } else { ctx.fail(WinError::LOCK_VIOLATION, FALSE) };
    }
    let request = if reading {
        Request::Read { buffer, len }
    } else {
        let mut data = vec![0u8; host_len(len)];
        if let Err(fault) = abi::read_into(ctx.process(), ctx.env(), buffer, &mut data).or_fault()? {
            return ctx.fail(match target {
                Target::File { .. } => WinError::of_written(fault),
                Target::Stream(_) => WinError::of_buffer(fault),
            }, FALSE);
        }
        Request::Write { data }
    };
    let (outgoing, direction) = match (request, target) {
        (Request::Read { buffer, len }, Target::File { token, .. }) => {
            (Outgoing::Storage(Transfer::Read { file: token, offset, len }), Direction::Read { buffer })
        }
        (Request::Write { data }, Target::File { key, token, .. }) => {
            let data = crate::host::Payload::new(data);
            written(ctx, key, offset, &data)?;
            (Outgoing::Storage(Transfer::Write { file: token, offset, data }), Direction::Write)
        }
        (Request::Write { data }, Target::Stream(stream)) => (Outgoing::Console { stream, data }, Direction::Write),
        (Request::Read { .. }, Target::Stream(_)) => return Err(state("転送先の無い要求")),
    };
    let (file, position) = match target {
        Target::File { key, position, .. } => (Some(key), position),
        Target::Stream(_) => (None, 0),
    };
    let Some(io) = issue(ctx, outgoing, file)? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE) };
    let overlapped = match notice {
        Some(notice) => {
            overlapped::kept(ctx, notice)?;
            if let Some(key) = file {
                ctx.parts().1.files.seek(key, offset);
            }
            Some(Overlapped { notice, origin: position })
        }
        None => None,
    };
    Ok(Reply::Block(Pending::Transfer { io, direction, file, count, overlapped, error: None, fault: None, settled: false }))
}

/// 読み書きの結果の置き場 (転送量と OVERLAPPED)。0 の番地は無し。
type Outputs = (Option<Va>, Option<Area>);

/// 要求を出す前に、呼び出し元のスレッドの中で転送量を 0 に、OVERLAPPED の Internal を STATUS_PENDING にする。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の返事
/// - 後: 転送量が 0、[`overlapped::begun`] の OVERLAPPED @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送量を 0 にした後で OVERLAPPED に触れられない
///
/// 篩型で絞らない: 番地はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Result<Outputs, Reply>, End>)]
fn outputs(ctx: &mut Ctx<'_, '_, Kernel32>, count: u32, overlapped: u32) -> Result<Result<Outputs, Reply>, End> {
    let count = (count != 0).then(|| Va::new(count));
    if let Some(count) = count
        && let Err(reply) = ctx.write_or_raise(count, &0u32.to_le_bytes())?
    {
        return Ok(Err(reply));
    }
    if overlapped == 0 {
        return Ok(Ok((count, None)));
    }
    Ok(overlapped::begun(ctx, overlapped)?.map(|area| (count, Some(area))))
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
    Ok(abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()?.err().map(WinError::of_buffer))
}

/// 読み書きの相手。
#[derive(Clone, Copy, Debug)]
enum Target {
    /// ファイル。
    File {
        /// 開いているファイル。
        key: FileKey,
        /// ホストの印。
        token: FileToken,
        /// 今の位置。
        position: u64,
    },
    /// 標準出力か標準エラー。
    Stream(Stream),
}

/// NUL の装置の読み書き。
///
/// # 契約
/// - 拒む: [`overlapped::placed`] の拒むもの
/// - 後: 読み出しは、バッファに触れなければ ERROR_NOACCESS、OVERLAPPED があれば長さ 0 でも ERROR_HANDLE_EOF で FALSE、無ければ 0 バイトで TRUE。書き込みは、中身に触れずに全てを書いたことにして TRUE。どちらも位置を動かさない @test(sake::guests nuldevice::the_default_host_matches_windows) @test(sake::guests overlapedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書く途中で止まる
///
/// 篩型で絞らない: 番地と長さはゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, bool, (Va, u32), Option<Va>, Option<Area>) -> Result<Reply, End>)]
fn null_transfer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, reading: bool, (buffer, len): (Va, u32), count: Option<Va>, area: Option<Area>) -> Result<Reply, End> {
    if reading && let Some(error) = unwritable(ctx, buffer, len)? {
        return ctx.fail(error, FALSE);
    }
    let notice = match overlapped::placed(ctx, api, area, reading)? {
        Ok(placed) => placed.map(|(notice, _)| notice),
        Err(error) => return ctx.fail(error, FALSE),
    };
    if reading {
        return overlapped::finished(ctx, notice, if notice.is_some() { Status::EndOfFile } else { Status::Success }, 0);
    }
    if let Some(count) = count
        && let Err(reply) = ctx.write_or_raise(count, &len.to_le_bytes())?
    {
        return Ok(reply);
    }
    overlapped::finished(ctx, notice, Status::Success, len)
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
pub(in crate::win) enum Started {
    /// ファイルが無い。
    Missing,
    /// 空のファイル (開いて閉じた)。
    Empty,
    /// 読み込みを出してスレッドを止めた: 要求と、開いたままのファイル。
    Reading(IoId, FileKey),
}

/// ファイル全体の読み込みを始められない理由。Windows で測ったかは、呼び出し元の API ごとに違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Unstarted {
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
pub(in crate::win) enum Writers {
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
pub(in crate::win) fn read_whole<D: DllState>(ctx: &mut Ctx<'_, '_, D>, path: &HostPath, writers: Writers) -> Result<Result<Started, Unstarted>, End> {
    let opened = match ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => opened,
        Err(StorageError::NotFound) => return Ok(Ok(Started::Missing)),
        Err(StorageError::PathNotFound) => return Ok(Err(Unstarted::NoDirectory)),
        Err(StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed) => return Ok(Err(Unstarted::Unopenable)),
    };
    let share = Share { read: true, write: writers == Writers::Allowed, delete: false };
    let folded = path.folded();
    if ctx.core().files.conflicts(&folded, true, false, share) || ctx.core().files.locked(&folded, Span::within(0, opened.len), Usage::Read) {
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
    let key = ctx.parts().1.files.insert(opened.file, folded, true, false, share, opened.len);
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
#[flux_rs::spec(fn(IoOutcome, u64, &[u8]) -> Result<Option<&[u8]>, End>)]
pub(in crate::win) fn whole_bytes(outcome: IoOutcome, expected: u64, data: &[u8]) -> Result<Option<&[u8]>, End> {
    let IoOutcome::Done { transferred } = outcome else { return Ok(None) };
    let whole = data.get(..host_len(u32::try_from(transferred).map_err(|_| state("32 ビットに収まらない転送量"))?)).ok_or(state("転送量より短い内容"))?;
    Ok((transferred == expected).then_some(whole))
}

#[cfg(kani)]
mod proofs;
