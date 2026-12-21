//! 標準のハンドルとファイルの読み書き (kernel32 の GetStdHandle・ReadFile・WriteFile・SetEndOfFile)。
//!
//! SetEndOfFile (Windows 実機 guest/setend.golden): ファイルの長さを今の位置にする (縮めるか、0 で伸ばす)。位置は動かさず、
//! 成功しても最後のエラーは変えない。書けないハンドルは ERROR_ACCESS_DENIED、閉じたか無いハンドルは ERROR_INVALID_HANDLE で
//! FALSE。

use crate::win::cases::Kernel32Case;
use kome::{
    Deadline, Interruptible, IoId, IoLinks, WaitMode, WaitStart,
};

use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::{Direction, Outgoing, Pending, Reply, access_violation, state};
use crate::end::{End, or_limit};
use crate::guest::{Va, host_len};
use crate::host::Transfer;
use crate::svc::files::FileKey;
use sake_cpu::exec::Access;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetStdHandle", get_std_handle),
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
    let [input, output, error] = ctx.dll().std_handles;
    let handle = match which {
        STD_INPUT_HANDLE => input,
        STD_OUTPUT_HANDLE => output,
        STD_ERROR_HANDLE => error,
        _ => return ctx.fail(WinError::INVALID_HANDLE, INVALID_HANDLE_VALUE),
    };
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: 疑似ハンドル、ファイルでないカーネルのオブジェクトかコンソールかレジストリのハンドル (Windows で測っていない)、同じファイルへの同時の同期読み書きなら `End`。ファイルかスレッドの状態が無いか、要求の前に終端が届けば内部の不変条件の違反
/// - 後: 無いハンドルは ERROR_INVALID_HANDLE、書けないハンドルは ERROR_ACCESS_DENIED で FALSE。他は長さを今の位置にする要求を出してスレッドを待たせ、済めば位置を変えず最後のエラーも変えずに TRUE @test(sake::guests setend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待機を登録した後で要求を出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_end_of_file(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (u32,)) -> Result<Reply, End> {
    const API: &str = "SetEndOfFile";
    pseudo(API, handle)?;
    let Some(object) = ctx.core().handles.get(Handle(handle)) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    let key = match object {
        Object::File(key) => key,
        Object::ConsoleOutput(_) | Object::ConsoleInput => return Err(unsupported(API, Kernel32Case::ResizeConsole)),
        Object::Key(_) => return Err(unsupported(API, Kernel32Case::RegistryKeyHandle)),
        Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) => {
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
    let (token, len) = (open.token(), open.position());
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Resize { file: token, len }), Some(key))? else {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE);
    };
    let direction = Direction::Resize { len };
    Ok(Reply::Block(Pending::Transfer { io, direction, file: Some(key), count: Va::new(0), error: None, fault: None, settled: false }))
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

/// `ReadFile` (`buffer_access` が書き込み) と `WriteFile` (読み出し)。
///
/// # 契約
/// - 拒む: OVERLAPPED、転送量の出力先が無い、疑似ハンドル、コンソールの出力からの読み出しかコンソールの入力、同じファイルへの同時の同期読み書きなら `End`。ファイルかスレッドの状態が無いか、要求の前に終端が届けば内部の不変条件の違反
/// - 後: 転送量を 0 にしてから、無いハンドル・ファイルでないハンドルは ERROR_INVALID_HANDLE、許されない向きは ERROR_ACCESS_DENIED、触れないバッファは ERROR_NOACCESS で FALSE。長さ 0 なら TRUE。他は待機を登録してから要求を出し、ファイルの要求を数えてスレッドを待たせる
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 転送量を 0 にした後で拒むか、待機を登録した後で要求を出す途中で止まる
/// - 順序: 転送量を 0 にしてからハンドルを確かめ、バッファを確かめてから待機を登録し、その後で要求を出す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, [u32; 5], Access) -> Result<Reply, End>)]
fn transfer(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    api: &'static str,
    [handle, buffer, len, count, overlapped]: [u32; 5],
    buffer_access: Access,
) -> Result<Reply, End> {
    let at = ctx.at();
    let reading = buffer_access == Access::Write;
    if overlapped != 0 {
        return Err(unsupported(api, Kernel32Case::OverlappedGiven));
    }
    if count == 0 {
        return Err(unsupported(api, Kernel32Case::NoOverlappedNoCountOut));
    }
    pseudo(api, handle)?;
    // 転送量は、要求を出す前に呼び出し元のスレッドの中で 0 にする。
    let count = Va::new(count);
    if let Err(fault) = abi::write_u32(ctx.process(), ctx.env(), count, 0).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let Some(object) = ctx.core().handles.get(Handle(handle)) else {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    };
    let (file, stream) = match object {
        Object::File(key) => (Some(key), None),
        Object::ConsoleOutput(stream) if !reading => (None, Some(stream)),
        Object::ConsoleOutput(_) => return Err(unsupported(api, Kernel32Case::ReadConsoleOutput)),
        Object::ConsoleInput => return Err(unsupported(api, Kernel32Case::ConsoleInput)),
        Object::Key(_) => return Err(unsupported(api, Kernel32Case::RegistryKeyHandle)),
        Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    let file_state = match file {
        Some(key) => {
            let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
            let allowed = if reading { open.readable() } else { open.writable() };
            if !allowed {
                return ctx.fail(WinError::ACCESS_DENIED, FALSE);
            }
            if open.busy() {
                return Err(unsupported(api, Kernel32Case::ConcurrentSyncReadWrite));
            }
            Some((key, open.token(), open.position()))
        }
        None => None,
    };
    if len == 0 {
        return Ok(Reply::Return(TRUE));
    }
    // カーネルは要求を受け付ける前にバッファの全体を確かめ、触れなければエラーを返す。
    let buffer = Va::new(buffer);
    let request = if reading {
        if abi::probe(ctx.process(), ctx.env(), buffer, host_len(len), Access::Write).or_fault()?.is_err() {
            return ctx.fail(WinError::NOACCESS, FALSE);
        }
        Request::Read { buffer, len }
    } else {
        let mut data = vec![0u8; host_len(len)];
        if abi::read_into(ctx.process(), ctx.env(), buffer, &mut data).or_fault()?.is_err() {
            return ctx.fail(WinError::NOACCESS, FALSE);
        }
        Request::Write { data }
    };
    let (outgoing, direction) = match (request, file_state, stream) {
        (Request::Read { buffer, len }, Some((_, token, offset)), _) => {
            (Outgoing::Storage(Transfer::Read { file: token, offset, len }), Direction::Read { buffer })
        }
        (Request::Write { data }, Some((_, token, offset)), _) => {
            (Outgoing::Storage(Transfer::Write { file: token, offset, data: crate::host::Payload::new(data) }), Direction::Write)
        }
        (Request::Write { data }, None, Some(stream)) => (Outgoing::Console { stream, data }, Direction::Write),
        (Request::Read { .. } | Request::Write { .. }, None, _) => return Err(state("転送先の無い要求")),
    };
    let file = file_state.map(|(key, _, _)| key);
    let Some(io) = issue(ctx, outgoing, file)? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE) };
    Ok(Reply::Block(Pending::Transfer { io, direction, file, count, error: None, fault: None, settled: false }))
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Outgoing, Option<FileKey>) -> Result<Option<IoId>, End>)]
pub(in crate::win) fn issue(ctx: &mut Ctx<'_, '_, Kernel32>, outgoing: Outgoing, file: Option<FileKey>) -> Result<Option<IoId>, End> {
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
