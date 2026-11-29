//! 実装している Win32 の関数。
//!
//! 一つの関数は、表 [`APIS`] の一行と、引数を固定長の配列で受け取る処理の関数からなる。
//! 引数の数は処理の関数の型から決まるので、表の数と処理が食い違うことはない。各関数の契約
//! (扱う使い方、返す値とエラー、扱わない使い方) は `docs/apis.toml` の台帳が持ち、sake-lint が
//! 表と台帳の一致を確かめる。

use kome::{
    Deadline, Duration, Interruptible, IoLinks, Resource, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart,
};

use super::error::{INFINITE, INVALID_HANDLE_VALUE, STILL_ACTIVE, WAIT_FAILED, WinError};
use super::handles::{Handle, Object};
use super::path::{MAX_PATH_CHARS, PathError, resolve};
use super::{Direction, Env, Outgoing, Pending, Reply, Windows, access_violation, state};
use crate::end::{End, Unsupported, or_limit};
use crate::guest::{Va, host_len};
use crate::host::{Create, OpenHow, StorageError, Transfer};
use crate::svc::files::Share;
use sake_cpu::exec::Access;

/// 引数の数の上限。
pub const MAX_ARGS: usize = 12;

/// 一つの呼び出し。
#[derive(Debug)]
pub struct Call<'a> {
    /// 呼び出したスレッド。
    pub thread: ThreadId,
    /// 呼び出された入口のアドレス (例外の発生位置に使う)。
    pub eip: u32,
    /// スタックから読んだ引数。
    pub args: &'a [u32],
}

/// 処理の関数の型。
pub type Handler = fn(&mut Windows, &mut Env<'_>, &Call<'_>) -> Result<Reply, End>;

/// 表の一行。
#[derive(Clone, Copy, Debug)]
pub struct Api {
    /// モジュール (小文字、拡張子なし)。
    pub module: &'static str,
    /// 関数の名前。
    pub name: &'static str,
    /// 引数の数 (stdcall で呼び出し先が捨てる 4 バイトの数)。
    pub args: u8,
    /// 処理。
    pub call: Handler,
}

/// 呼び出したスレッドと位置。
#[derive(Clone, Copy, Debug)]
pub(crate) struct At {
    /// 呼び出したスレッド。
    pub(crate) thread: ThreadId,
    /// 呼び出された入口のアドレス。
    pub(crate) eip: u32,
}

/// 表の一行を作る。引数の数を処理の関数の配列の長さから決める。
macro_rules! api {
    ($module:literal, $name:literal, $handler:ident, $count:literal) => {
        Api {
            module: $module,
            name: $name,
            args: $count,
            call: |win, env, call| {
                let args: [u32; $count] =
                    call.args.try_into().map_err(|_| $crate::end::End::Broken($crate::end::Broken::State("引数の数が表と違う")))?;
                $handler(win, env, $crate::win::api::At { thread: call.thread, eip: call.eip }, args)
            },
        }
    };
}
pub(crate) use api;

/// 実装している関数。
pub static APIS: [Api; 16] = [
    api!("kernel32", "GetStdHandle", get_std_handle, 1),
    api!("kernel32", "WriteFile", write_file, 5),
    api!("kernel32", "ReadFile", read_file, 5),
    api!("kernel32", "CreateFileA", create_file_a, 7),
    api!("kernel32", "CloseHandle", close_handle, 1),
    api!("kernel32", "VirtualAlloc", virtual_alloc, 4),
    api!("kernel32", "VirtualFree", virtual_free, 3),
    api!("kernel32", "CreateEventA", create_event_a, 4),
    api!("kernel32", "SetEvent", set_event, 1),
    api!("kernel32", "WaitForSingleObject", wait_for_single_object, 2),
    api!("kernel32", "CreateThread", create_thread, 6),
    api!("kernel32", "GetExitCodeThread", get_exit_code_thread, 2),
    api!("kernel32", "GetLastError", get_last_error, 0),
    api!("kernel32", "SetLastError", set_last_error, 1),
    api!("kernel32", "ExitProcess", exit_process, 1),
    api!("kernel32", "GetCurrentThreadId", get_current_thread_id, 0),
];

/// 関数の表 (kernel32・user32・gdi32・winmm・ddraw)。境界の入口は (表の番号、表の中の位置) で関数を指す。
pub static TABLES: [&[Api]; 23] = [&APIS, &super::sync::APIS, &super::user::api::APIS, &super::gdi::api::APIS, &super::winmm::api::APIS, &super::ddraw::api::APIS, &super::slots::APIS, &super::process::APIS, &super::environ::APIS, &super::crt::APIS, &super::seek::APIS, &super::threading::APIS, &super::codepage::APIS, &super::console::APIS, &super::library::APIS, &super::exception::APIS, &super::mutex::APIS, &super::clock::APIS, &super::dynamic::APIS, &super::winmm::timer::APIS, &super::resource::APIS, &super::user::keyboard::APIS, &super::nls::APIS];

/// 表の中の関数を探す。
#[must_use]
pub fn find(module: &str, name: &str) -> Option<(usize, usize)> {
    TABLES.iter().enumerate().find_map(|(table, apis)| {
        apis.iter().position(|spec| spec.module == module && spec.name == name).map(|index| (table, index))
    })
}

/// `module` の関数 (全ての表から、表の順に)。
pub fn module(module: &'static str) -> impl Iterator<Item = &'static Api> {
    TABLES.iter().flat_map(|apis| apis.iter()).filter(move |spec| spec.module == module)
}

/// 表の番号と位置の関数。
#[must_use]
pub fn get(table: usize, index: usize) -> Option<&'static Api> {
    TABLES.get(table).and_then(|apis| apis.get(index))
}

pub(crate) const fn unsupported(api: &'static str, case: &'static str) -> End {
    End::Unsupported(Unsupported::Api { api, case })
}

/// ゲストのバッファ `addr` へ `bytes` を書く。書けなければ、呼び出し元のスレッドのアクセス違反の
/// 例外 (`Err` の返事)。
pub(crate) fn write_guest(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    Ok(env.mem(win.process, |mem| mem.write(Va::new(addr), bytes))?.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

pub(crate) const TRUE: u32 = 1;
pub(crate) const FALSE: u32 = 0;
/// 現在のプロセスと現在のスレッドを表す疑似ハンドル。
const CURRENT_PROCESS: u32 = 0xFFFF_FFFF;
const CURRENT_THREAD: u32 = 0xFFFF_FFFE;

const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6;
const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5;
const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4;

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 0x1;
const FILE_SHARE_WRITE: u32 = 0x2;
const FILE_SHARE_DELETE: u32 = 0x4;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const CREATE_NEW: u32 = 1;
const CREATE_ALWAYS: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const OPEN_ALWAYS: u32 = 4;
const TRUNCATE_EXISTING: u32 = 5;

/// 疑似ハンドルを通常のハンドルの代わりに渡された。
pub(super) fn pseudo(api: &'static str, value: u32) -> Result<(), End> {
    if value == CURRENT_PROCESS || value == CURRENT_THREAD {
        return Err(unsupported(api, "現在のプロセスまたはスレッドの疑似ハンドル"));
    }
    Ok(())
}

fn get_current_thread_id(win: &mut Windows, _: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    let id = win.threads.get(&at.thread).map(|entry| entry.id).ok_or(state("スレッドの状態が無い"))?;
    Ok(Reply::Return(id))
}

fn get_std_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [which]: [u32; 1]) -> Result<Reply, End> {
    let [input, output, error] = win.std_handles;
    let handle = match which {
        STD_INPUT_HANDLE => input,
        STD_OUTPUT_HANDLE => output,
        STD_ERROR_HANDLE => error,
        _ => return win.fail(env, at.thread, WinError::INVALID_HANDLE, INVALID_HANDLE_VALUE),
    };
    Ok(Reply::Return(handle.0))
}

fn get_last_error(win: &mut Windows, env: &mut Env<'_>, at: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(win.last_error(env, at.thread)?))
}

fn set_last_error(win: &mut Windows, env: &mut Env<'_>, at: At, [code]: [u32; 1]) -> Result<Reply, End> {
    win.set_last_error(env, at.thread, WinError(code))?;
    Ok(Reply::Return(0))
}

fn exit_process(win: &mut Windows, env: &mut Env<'_>, at: At, [code]: [u32; 1]) -> Result<Reply, End> {
    win.exit_process(env, at.thread, code)
}

fn virtual_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, kind, protect]: [u32; 4]) -> Result<Reply, End> {
    match win.virtual_alloc(env, addr, size, kind, protect)? {
        Ok(base) => Ok(Reply::Return(base)),
        Err(error) => win.fail(env, at.thread, error, 0),
    }
}

fn virtual_free(win: &mut Windows, env: &mut Env<'_>, at: At, [addr, size, kind]: [u32; 3]) -> Result<Reply, End> {
    match win.virtual_free(env, addr, size, kind)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => win.fail(env, at.thread, error, FALSE),
    }
}

/// 開き方の指定 (`dwCreationDisposition`) を記憶域の開き方にする。
fn disposition(value: u32) -> Option<(Create, bool)> {
    match value {
        CREATE_NEW => Some((Create::New, false)),
        CREATE_ALWAYS => Some((Create::IfMissing, true)),
        OPEN_EXISTING => Some((Create::Never, false)),
        OPEN_ALWAYS => Some((Create::IfMissing, false)),
        TRUNCATE_EXISTING => Some((Create::Never, true)),
        _ => None,
    }
}

fn create_file_a(
    win: &mut Windows,
    env: &mut Env<'_>,
    at: At,
    [name, access, share, security, how, flags, template]: [u32; 7],
) -> Result<Reply, End> {
    const API: &str = "CreateFileA";
    if security != 0 {
        return Err(unsupported(API, "セキュリティ属性の指定"));
    }
    if template != 0 {
        return Err(unsupported(API, "テンプレートのファイル"));
    }
    if flags != 0 && flags != FILE_ATTRIBUTE_NORMAL {
        return Err(unsupported(API, "FILE_ATTRIBUTE_NORMAL 以外の属性とフラグ"));
    }
    if access == 0 || access & !(GENERIC_READ | GENERIC_WRITE) != 0 {
        return Err(unsupported(API, "GENERIC_READ と GENERIC_WRITE 以外のアクセス"));
    }
    if share & !(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE) != 0 {
        return Err(unsupported(API, "FILE_SHARE_* 以外の共有の指定"));
    }
    let (read, write) = (access & GENERIC_READ != 0, access & GENERIC_WRITE != 0);
    let Some((create, truncate)) = disposition(how) else {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE);
    };
    if how == TRUNCATE_EXISTING && !write {
        return Err(unsupported(API, "GENERIC_WRITE の無い TRUNCATE_EXISTING"));
    }
    if name == 0 {
        return Err(unsupported(API, "NULL の名前"));
    }
    let limit = MAX_PATH_CHARS.saturating_add(1);
    let text = match env.mem(win.process, |mem| mem.read_c_string(Va::new(name), limit))? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(API, "MAX_PATH を超える名前")),
        // 名前の変換は呼び出し元のスレッドの中で行うので、読めなければ例外になる。
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let path = match resolve(&text) {
        Ok(path) => path,
        Err(PathError::Guest(error)) => return win.fail(env, at.thread, error, INVALID_HANDLE_VALUE),
        Err(PathError::Unsupported(case)) => return Err(unsupported(API, case)),
    };
    let folded = path.folded();
    let share = Share { read: share & FILE_SHARE_READ != 0, write: share & FILE_SHARE_WRITE != 0 };
    if win.files.conflicts(&folded, read, write, share) {
        return win.fail(env, at.thread, WinError::SHARING_VIOLATION, INVALID_HANDLE_VALUE);
    }
    let opened = match env.host.open(&path, OpenHow { read, write, create, truncate }) {
        Ok(opened) => opened,
        Err(error) => {
            let error = match error {
                StorageError::NotFound => WinError::FILE_NOT_FOUND,
                StorageError::PathNotFound => WinError::PATH_NOT_FOUND,
                StorageError::AccessDenied | StorageError::IsDirectory => WinError::ACCESS_DENIED,
                StorageError::AlreadyExists => WinError::FILE_EXISTS,
                StorageError::Failed => return Err(End::Host(error)),
            };
            return win.fail(env, at.thread, error, INVALID_HANDLE_VALUE);
        }
    };
    let key = win.files.insert(opened.file, folded, read, write, share, opened.len);
    let Some(handle) = win.handles.insert(Object::File(key)) else {
        win.files.close(key, env.host);
        return Err(End::Limit(Resource::HostMemory));
    };
    let reopened = opened.existed && (how == CREATE_ALWAYS || how == OPEN_ALWAYS);
    let error = if reopened { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
    win.set_last_error(env, at.thread, error)?;
    Ok(Reply::Return(handle.0))
}

/// 同期の読み書きの、向きごとに違う部分。
enum Request {
    Read { buffer: Va, len: u32 },
    Write { data: Vec<u8> },
}

fn read_file(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, buffer, len, count, overlapped]: [u32; 5]) -> Result<Reply, End> {
    transfer(win, env, at, "ReadFile", [handle, buffer, len, count, overlapped], Access::Write)
}

fn write_file(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, buffer, len, count, overlapped]: [u32; 5]) -> Result<Reply, End> {
    transfer(win, env, at, "WriteFile", [handle, buffer, len, count, overlapped], Access::Read)
}

/// `ReadFile` (`buffer_access` が書き込み) と `WriteFile` (読み出し)。
fn transfer(
    win: &mut Windows,
    env: &mut Env<'_>,
    at: At,
    api: &'static str,
    [handle, buffer, len, count, overlapped]: [u32; 5],
    buffer_access: Access,
) -> Result<Reply, End> {
    let reading = buffer_access == Access::Write;
    if overlapped != 0 {
        return Err(unsupported(api, "OVERLAPPED の指定"));
    }
    if count == 0 {
        return Err(unsupported(api, "OVERLAPPED も転送量の出力先も無い呼び出し"));
    }
    pseudo(api, handle)?;
    // 転送量は、要求を出す前に呼び出し元のスレッドの中で 0 にする。
    let count = Va::new(count);
    if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(count, 0))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let Some(object) = win.handles.get(Handle(handle)) else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    };
    let (file, stream) = match object {
        Object::File(key) => (Some(key), None),
        Object::ConsoleOutput(stream) if !reading => (None, Some(stream)),
        Object::ConsoleOutput(_) => return Err(unsupported(api, "コンソールの出力からの読み出し")),
        Object::ConsoleInput => return Err(unsupported(api, "コンソールの入力")),
        Object::Event(_) | Object::Thread(_) | Object::Mutex(_) => return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE),
    };
    let file_state = match file {
        Some(key) => {
            let open = win.files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
            let allowed = if reading { open.readable() } else { open.writable() };
            if !allowed {
                return win.fail(env, at.thread, WinError::ACCESS_DENIED, FALSE);
            }
            if open.busy() {
                return Err(unsupported(api, "同じファイルへの同時の同期読み書き"));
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
        if env.mem(win.process, |mem| mem.probe(buffer, host_len(len), Access::Write))?.is_err() {
            return win.fail(env, at.thread, WinError::NOACCESS, FALSE);
        }
        Request::Read { buffer, len }
    } else {
        let mut data = vec![0u8; host_len(len)];
        if env.mem(win.process, |mem| mem.read(buffer, &mut data))?.is_err() {
            return win.fail(env, at.thread, WinError::NOACCESS, FALSE);
        }
        Request::Write { data }
    };
    let (outgoing, direction) = match (request, file_state, stream) {
        (Request::Read { buffer, len }, Some((_, token, offset)), _) => {
            (Outgoing::Storage(Transfer::Read { file: token, offset, len }), Direction::Read { buffer })
        }
        (Request::Write { data }, Some((_, token, offset)), _) => {
            (Outgoing::Storage(Transfer::Write { file: token, offset, data }), Direction::Write)
        }
        (Request::Write { data }, None, Some(stream)) => (Outgoing::Console { stream, data }, Direction::Write),
        (Request::Read { .. } | Request::Write { .. }, None, _) => return Err(state("転送先の無い要求")),
    };
    let io_done = win.threads.get(&at.thread).ok_or(state("スレッドの状態が無い"))?.io_done;
    let io = match or_limit(env.kernel.prepare_io(win.process, IoLinks::NONE.with_notify(io_done)))? {
        Ok(io) => io,
        Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, FALSE),
    };
    // 待機を先に登録する。登録できなければ、要求はまだ出していないので取り下げられる。
    match or_limit(env.kernel.wait(at.thread, &[io_done], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {}
        Ok(WaitStart::Done(_)) => return Err(state("終端の通知が要求の前に届いている")),
        Err(_) => {
            env.kernel.release_io(io)?;
            return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, FALSE);
        }
    }
    env.outgoing.insert(io, outgoing);
    env.kernel.issue_io(io)?;
    let file = file_state.map(|(key, _, _)| key);
    if let Some(key) = file {
        win.files.begin(key);
    }
    win.transfers.insert(io, at.thread);
    Ok(Reply::Block(Pending::Transfer { io, direction, file, count, error: None, fault: None, settled: false }))
}

fn create_event_a(win: &mut Windows, env: &mut Env<'_>, at: At, [security, manual, initial, name]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "CreateEventA";
    if security != 0 {
        return Err(unsupported(API, "セキュリティ属性の指定"));
    }
    if name != 0 {
        return Err(unsupported(API, "名前つきのイベント"));
    }
    let mode = if manual != 0 { SignalMode::Keep } else { SignalMode::Consume };
    let spec = SignalSpec::new(mode, 1).starting_at(u64::from(initial != 0));
    let object = match or_limit(env.kernel.create_object(win.process, spec))? {
        Ok(object) => object,
        Err(_) => return win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, 0),
    };
    let Some(handle) = win.handles.insert(Object::Event(object)) else {
        env.kernel.release_object(win.process, object)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(handle.0))
}

fn set_event(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    pseudo("SetEvent", handle)?;
    match win.handles.get(Handle(handle)) {
        Some(Object::Event(object)) => {
            env.kernel.signal(object, SignalOp::Set(1))?;
            Ok(Reply::Return(TRUE))
        }
        Some(Object::ConsoleInput | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Mutex(_)) | None => {
            win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE)
        }
    }
}

fn wait_for_single_object(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, millis]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "WaitForSingleObject";
    pseudo(API, handle)?;
    let deadline = if millis == INFINITE {
        Deadline::Never
    } else {
        let span = Duration::from_nanos(u64::from(millis).saturating_mul(1_000_000));
        env.kernel.now().checked_add(span).map_or(Deadline::Never, Deadline::At)
    };
    let object = match win.handles.get(Handle(handle)) {
        Some(Object::Event(object)) => object,
        Some(Object::Thread(id)) => win.records.get(&id).ok_or(state("スレッドのハンドルに記録が無い"))?.exit,
        Some(Object::Mutex(key)) => return super::mutex::wait(win, env, at, key, deadline),
        Some(Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_)) => {
            return Err(unsupported(API, "ファイルとコンソールのハンドルの待機"));
        }
        None => return win.fail(env, at.thread, WinError::INVALID_HANDLE, WAIT_FAILED),
    };
    match or_limit(env.kernel.wait(at.thread, &[object], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Done(outcome)) => Ok(Reply::Return(super::wait_value(outcome)?)),
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Wait)),
        Err(_) => win.fail(env, at.thread, WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

fn create_thread(
    win: &mut Windows,
    env: &mut Env<'_>,
    at: At,
    [security, stack, start, parameter, flags, id_out]: [u32; 6],
) -> Result<Reply, End> {
    const API: &str = "CreateThread";
    if security != 0 {
        return Err(unsupported(API, "セキュリティ属性の指定"));
    }
    if flags != 0 {
        return Err(unsupported(API, "CREATE_SUSPENDED などの作成フラグ"));
    }
    let stack = if stack == 0 { win.default_stack } else { stack };
    let id = match win.spawn(env, Va::new(start), parameter, stack, crate::win::TlsReason::ThreadAttach)? {
        Ok(id) => id,
        Err(_) => return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
    };
    let handle = win.handles.insert(Object::Thread(id)).ok_or(End::Limit(Resource::HostMemory))?;
    let record = win.records.get_mut(&id).ok_or(state("作ったスレッドの記録が無い"))?;
    record.handles = record.handles.saturating_add(1);
    if id_out != 0 {
        // ID は作成の後に呼び出し元のスレッドの中で書く。書けなければ、スレッドは動いたまま例外になる。
        if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(Va::new(id_out), id))? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
    }
    Ok(Reply::Return(handle.0))
}

fn get_exit_code_thread(win: &mut Windows, env: &mut Env<'_>, at: At, [handle, code_out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetExitCodeThread";
    pseudo(API, handle)?;
    let id = match win.handles.get(Handle(handle)) {
        Some(Object::Thread(id)) => id,
        Some(Object::Event(_) | Object::File(_) | Object::ConsoleInput | Object::ConsoleOutput(_) | Object::Mutex(_)) | None => {
            return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
        }
    };
    let code = win.records.get(&id).ok_or(state("スレッドのハンドルに記録が無い"))?.code.unwrap_or(STILL_ACTIVE);
    // 問い合わせの結果は、呼び出し元のスレッドの中で出力先へ写す。
    if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(Va::new(code_out), code))? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    Ok(Reply::Return(TRUE))
}

fn close_handle(win: &mut Windows, env: &mut Env<'_>, at: At, [handle]: [u32; 1]) -> Result<Reply, End> {
    pseudo("CloseHandle", handle)?;
    match win.handles.remove(Handle(handle)) {
        None => win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE),
        Some(object) => {
            match object {
                Object::ConsoleInput | Object::ConsoleOutput(_) => {}
                Object::File(key) => win.files.close(key, env.host),
                Object::Event(object) => env.kernel.release_object(win.process, object)?,
                Object::Mutex(key) => super::mutex::close(win, env, key)?,
                Object::Thread(id) => {
                    let record = win.records.get_mut(&id).ok_or(state("スレッドのハンドルに記録が無い"))?;
                    record.handles = record.handles.checked_sub(1).ok_or(state("スレッドのハンドルの数"))?;
                    win.sweep_record(env, id)?;
                }
            }
            Ok(Reply::Return(TRUE))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_within_a_module() {
        for (index, api) in APIS.iter().enumerate() {
            let later = APIS.iter().skip(index.saturating_add(1));
            assert!(later.clone().all(|other| other.module != api.module || other.name != api.name), "{}", api.name);
            assert!(usize::from(api.args) <= MAX_ARGS, "{}", api.name);
        }
    }

    #[test]
    fn every_disposition_has_one_meaning() {
        for value in 0..16 {
            let expected = match value {
                1 => Some((Create::New, false)),
                2 => Some((Create::IfMissing, true)),
                3 => Some((Create::Never, false)),
                4 => Some((Create::IfMissing, false)),
                5 => Some((Create::Never, true)),
                _ => None,
            };
            assert_eq!(disposition(value), expected, "{value}");
        }
    }
}
