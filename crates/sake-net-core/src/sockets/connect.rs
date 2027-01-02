//! `connect` と `accept`。接続の規則は [`crate::winsock::stream`]。
//!
//! Windows 実機 (guest/winstream.golden・winwait.golden) で測った引数の扱い: 受け付けは、列が空なら引数を見ず、16 に足りない長さは WSAEFAULT で接続を列に残す。長さが NULL なら番地を
//! 書かない。受け付けたソケットは、待ち受けの待たない設定を引き継ぐ。

use sake_core::end::Broken;
use sake_kernel32_core::handles::{Object, SocketKey};
use sake_winapi::args::{DataLength, SocketHandle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use super::blocking::{Blocking, Flow, Outcome, SocketAsk, Tried, blocking, told_after};
use super::waiting::{Call, Next, Waiting};
use super::{Opened, answered, done, error_of_denied, failed, put_name, told, too_short};
use crate::cases::Ws2_32Case;
use crate::inet::Transport;
use crate::socket::Family;
use crate::winsock::stream::{Connected, Dial, Failure};

blocking!(
    /// `connect(ソケット, 番地, 長さ)`。
    Connect, (SocketHandle, Va, DataLength), connect
);
blocking!(
    /// `accept(ソケット, 番地, 長さの入れ物)`。
    Accept, (SocketHandle, Va, Va), accept
);

/// 成功して 0。
const fn succeeded() -> Tried {
    Tried::done(done())
}

/// 失敗が分かる時刻 `at` が来ていれば理由 `failure` で失敗し、まだなら待つ。
pub(super) const fn timed_out(state: &Blocking<'_>, at: u64, failure: Failure) -> Tried {
    if state.now >= at { Tried::done(failed(told(failure))) } else { Tried::wait(Call::Connect { at, failure }) }
}

/// 外へ頼んだ接続の成り行きを一度確かめる。
pub(super) fn dialing(state: &Blocking<'_>, key: SocketKey) -> Tried {
    let owner = state.winsock.owner(key);
    let machine = &*state.winsock.machine;
    if machine.dialing(owner) {
        return Tried::wait(Call::Dialing);
    }
    match machine.failure_by_now(owner, state.now) {
        Some(failure) => Tried::done(failed(told(failure))),
        None => succeeded(),
    }
}

/// UDP は相手を決めて 0。TCP は待ち受けにつながれば 0 (待たないソケットは WSAEWOULDBLOCK)、いなければ後で失敗する。
fn connect(state: &mut Blocking<'_>, (socket, address, length): (SocketHandle, Va, DataLength)) -> Result<Flow, Halt> {
    state.with_opened(socket, |state, opened| connect_to(state, socket, opened, (address, length.0)))
}

fn connect_to(state: &mut Blocking<'_>, socket: SocketHandle, Opened { key, transport, family }: Opened, name: (Va, u32)) -> Result<Flow, Halt> {
    let to = match state.inet_destination(family, name)? {
        Ok(to) => to,
        Err(error) => return Ok(Step::Done(failed(error))),
    };
    let owner = state.winsock.owner(key);
    if transport == Transport::Datagram {
        let answer = state.winsock.machine.datagram_connect(owner, to);
        return Ok(told_after(answered(answer), true));
    }
    let nonblocking = state.nonblocking(key)?;
    let dial = Dial { to, now: state.now };
    let would_block = failed(WinError::WSA_WOULD_BLOCK);
    let waiting = |call| Waiting { socket: socket.0, key, call };
    Ok(match state.winsock.machine.connect(owner, dial) {
        Err(denied) => Step::Done(failed(error_of_denied(denied))),
        Ok(Connected::Joined) => told_after(if nonblocking { would_block } else { done() }, true),
        Ok(Connected::Dialing) if nonblocking => told_after(would_block, true),
        Ok(Connected::Dialing) => Step::Ask(SocketAsk::Ring, Next::Attempt(waiting(Call::Dialing))),
        Ok(Connected::FailedAt { at, failure }) if nonblocking => {
            state.winsock.machine.fail_later(owner, at, failure);
            told_after(would_block, true)
        }
        Ok(Connected::FailedAt { at, failure }) => return state.run(waiting(Call::Connect { at, failure })),
    })
}

/// 列の初めの接続のソケットを返す。列が空なら待ち、待たないソケットは WSAEWOULDBLOCK。
fn accept(state: &mut Blocking<'_>, (socket, name, length): (SocketHandle, Va, Va)) -> Result<Flow, Halt> {
    let key = match state.winsock.find(socket.0)? {
        Ok(key) => key,
        Err(error) => return Ok(Step::Done(failed(error))),
    };
    state.run(Waiting { socket: socket.0, key, call: Call::Accept { name, length } })
}

/// 受け付けを一度試す。
pub(super) fn accepting(state: &mut Blocking<'_>, key: SocketKey, (name, length): (Va, Va)) -> Result<Tried, Halt> {
    let (transport, family) = state.winsock.traits(key)?;
    let listener = state.winsock.owner(key);
    match state.winsock.machine.pending(listener, transport) {
        Err(denied) => return Ok(Tried::done(failed(error_of_denied(denied)))),
        Ok(false) if state.nonblocking(key)? => return Ok(Tried::done(failed(WinError::WSA_WOULD_BLOCK))),
        Ok(false) => return Ok(Tried::wait(Call::Accept { name, length })),
        Ok(true) => {}
    }
    if family == Family::Inet6 {
        return Err(Halt::Refused(Ws2_32Case::UnmeasuredInet6Name.into()));
    }
    let named = name.get() != 0 && length.get() != 0;
    if named && too_short(&mut state.guest, length)? {
        return Ok(Tried::done(failed(WinError::WSA_FAULT)));
    }
    let listening = state.winsock.entry(key)?;
    let (kind, nonblocking, listened) = (listening.kind, listening.nonblocking, listening.handle());
    let serial = state.winsock.table.serial().ok_or(Halt::Refused(Ws2_32Case::SocketsExhausted.into()))?;
    let made = SocketKey(serial);
    let handle = state.winsock.handles.insert(Object::Socket(made)).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    // 受け付けたソケットは、待ち受けの継ぎ方を引き継ぐ。
    let inherited = state.winsock.handles.inherited(listened) == Some(true);
    state.winsock.handles.set_inherited(handle, inherited);
    state.winsock.table.add(made, handle, (kind, family));
    state.winsock.entry(made)?.nonblocking = nonblocking;
    let owned = state.winsock.owner(made);
    let machine = &mut *state.winsock.machine;
    let accepted = machine.accept(listener, transport).map_err(|_| Halt::Broken(Broken::State("受け付けを待つ接続が無い")))?;
    let remote = accepted.remote;
    machine.adopt(owned, accepted);
    machine.event_accepted(listener, owned, state.now);
    if named {
        put_name(&mut state.guest, (name, length), remote)?;
    }
    Ok(Tried { outcome: Outcome::Accepted(Answer::fail(WinError::SUCCESS, handle.0)), changed: true })
}
