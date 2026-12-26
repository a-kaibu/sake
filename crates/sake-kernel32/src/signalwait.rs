//! 合図してから待つ (kernel32 の SignalObjectAndWait)。
//!
//! Windows 実機 (guest/signalwait.golden) で測った規則:
//! - 誤りは、合図するハンドルが無い (6)、待つハンドルが待てない (無ければ 6、権利が無ければ 5)、合図できない (種類が違えば 6、権利が無ければ 5、
//!   セマフォが最大なら 298、持っていない mutex は 288) の順に確かめる。誤りがあれば合図も待ちもしない。
//! - 合図した後で待つので、警告可能で積まれた手続きがあって待たずに戻っても、合図は立っている。

use sake::end::End;
use sake::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, api};
use sake::win::args::{Bool32, Millis};
use sake::win::ctx::Ctx;
use sake::win::error::{WAIT_FAILED, WinError};
use sake::win::handles::{Handle, Object};
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::wait::{aim, start};
use crate::{event, semaphore};
use sake::win::kernel32::mutex;
use sake::win::{Core, Reply};

/// 関数の表。
pub static APIS: [Api; 1] = [
    api!(Kernel32, "SignalObjectAndWait", signal_object_and_wait),
];

/// 合図するハンドルの指すもの。
#[derive(Clone, Copy, Debug)]
enum Signaled {
    /// 合図できるもの。
    Object(Object),
    /// 自分のプロセスかスレッドの疑似ハンドル (合図できない)。
    Ourselves,
}

/// `SignalObjectAndWait(合図するもの, 待つもの, ミリ秒, 警告可能)`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Handle, Millis, Bool32)) -> Result<Reply, End>)]
fn signal_object_and_wait(ctx: &mut Ctx<'_, '_, Kernel32>, (signal, wait, millis, alertable): (Handle, Handle, Millis, Bool32)) -> Result<Reply, End> {
    let Some(signaled) = signaled(ctx.core(), signal) else {
        return ctx.fail(WinError::INVALID_HANDLE, WAIT_FAILED);
    };
    let target = match aim(ctx, "SignalObjectAndWait", wait.0)? {
        Ok(target) => target,
        Err(error) => return ctx.fail(error, WAIT_FAILED),
    };
    match hand(ctx, signaled)? {
        Ok(()) => start(ctx, target, millis.0, alertable),
        Err(error) => ctx.fail(error, WAIT_FAILED),
    }
}

/// 合図するハンドルの指すもの。無ければ `None`。
fn signaled(core: &Core, handle: Handle) -> Option<Signaled> {
    if handle.0 == CURRENT_PROCESS || handle.0 == CURRENT_THREAD {
        return Some(Signaled::Ourselves);
    }
    core.handles.get(handle).map(Signaled::Object)
}

/// イベントなら立て、セマフォなら一つ増やし、mutex なら一度放す。できなければ何も変えずに最後のエラーを返す。
fn hand(ctx: &mut Ctx<'_, '_, Kernel32>, signaled: Signaled) -> Result<Result<(), WinError>, End> {
    match signaled {
        Signaled::Object(Object::Event(signal)) => event::set(ctx, signal, event::Mark::Set),
        Signaled::Object(Object::Semaphore(signal)) => match signal.rights.changes() {
            Ok(()) => Ok(semaphore::raise(ctx, signal.object, 1)?.map(drop)),
            Err(error) => Ok(Err(error)),
        },
        Signaled::Object(Object::Mutex(held)) => mutex::give(ctx, held.key),
        Signaled::Object(
            Object::Null | Object::Pipe(_) | Object::ConsoleOutput(_) | Object::File(_) | Object::Thread(_) | Object::Process(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_)
            | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Change(_) | Object::Port(_) | Object::Key(..) | Object::Desktop | Object::Station,
        )
        | Signaled::Ourselves => Ok(Err(WinError::INVALID_HANDLE)),
    }
}
