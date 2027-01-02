//! 完了ポートの知らせを送る関数と受ける関数。受ける関数は、知らせが無ければスレッドの起こす合図を待ち、
//! 解けた後で渡された知らせを書く (guest/iocp.golden)。

#[cfg(test)]
mod tests;

use kome::{ObjectId, ThreadId, WaitMode};
use sake_core::end::Broken;
use sake_num::Clamped as _;
use sake_save::Save;
use sake_winapi::args::{Bool32, DataLength, Handle, Millis, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};

use super::{Handed, Packet, PortKey, Ports, Want};
use crate::error::WinError;
use crate::status::Status;
use crate::wait::calls::Clock;
use crate::word::{FALSE, TRUE};

/// ポートの知らせを渡したスレッドを起こし、ポートの合図を立て下げする口。
pub trait Announce {
    /// 完了ポートの状態。
    fn ports(&mut self) -> &mut Ports;

    /// 知らせを渡したスレッド `thread` の起こす合図を立てる。
    ///
    /// # Errors
    ///
    /// 合図が無いか立てられなければ [`Halt`]。
    fn wake(&mut self, thread: ThreadId) -> Result<(), Halt>;

    /// 合図 `signal` を `set` の通りに立てるか下げる。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn level(&mut self, signal: ObjectId, set: bool) -> Result<(), Halt>;
}

/// 知らせを送る関数と受ける関数の触る所。
pub trait Receiving: Announce {
    /// `handle` の指す完了ポート。
    fn port_of(&self, handle: Handle) -> Option<PortKey>;

    /// 呼んだスレッド。
    fn thread(&self) -> ThreadId;

    /// 呼んだスレッドの起こす合図 (無ければ作る)。
    ///
    /// # Errors
    ///
    /// 作れなければ [`Halt`]。
    fn signal(&mut self) -> Result<ObjectId, Halt>;

    /// 時計。
    fn clock(&mut self) -> Clock<'_>;

    /// ゲストの `at` に `bytes` を書く。
    ///
    /// # Errors
    ///
    /// 書けなければ [`Halt::Fault`]。
    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt>;
}

/// 受ける待ちの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 待つポート。
    pub port: PortKey,
    /// 受けた知らせを書く所。
    pub want: Want,
}

/// 起こすスレッドの合図を立て、ポート `key` の合図を知らせの有無に合わせる。
///
/// # Errors
///
/// 合図を立てられなければ [`Halt`]。
///
/// # 契約
/// - 後: `woken` のそれぞれを起こし、`key` のポートがあれば知らせが残る間だけ立つ合図を合わせる @test(a_posted_packet_wakes_the_waiter)
pub fn announce<A: Announce + ?Sized>(to: &mut A, woken: &[ThreadId], key: PortKey) -> Result<(), Halt> {
    for thread in woken {
        to.wake(*thread)?;
    }
    show(to, key)
}

/// ポート `key` の合図を、知らせが残っていれば立て、無ければ下げる。
///
/// # Errors
///
/// 合図を立てられなければ [`Halt`]。
///
/// # 契約
/// - 後: ポートが無ければ何もしない @test(a_posted_packet_wakes_the_waiter)
pub fn show<A: Announce + ?Sized>(to: &mut A, key: PortKey) -> Result<(), Halt> {
    let Some(ready) = to.ports().ports.get(&key).map(|port| !port.packets.is_empty()) else { return Ok(()) };
    to.level(key.ready, ready)
}

/// ポート `key` に知らせ `packet` を足し、受けられる待ちを起こす。
///
/// # Errors
///
/// 合図を立てられなければ [`Halt`]。
///
/// # 契約
/// - 後: ポートが閉じていれば何もしない @test(a_posted_packet_wakes_the_waiter)
pub fn post<A: Announce + ?Sized>(to: &mut A, key: PortKey, packet: Packet) -> Result<(), Halt> {
    let Some(port) = to.ports().ports.get_mut(&key) else { return Ok(()) };
    port.packets.push_back(packet);
    let woken = to.ports().release(key);
    announce(to, &woken, key)
}

/// `PostQueuedCompletionStatus(port, count, key, overlapped)`。
///
/// # Errors
///
/// 合図を立てられなければ [`Halt`]。
///
/// # 契約
/// - 後: 知らせを足して TRUE、ポートでないハンドルは ERROR_INVALID_HANDLE で FALSE @test(a_posted_packet_is_received) @test(sake::guests iocp::the_default_host_matches_windows)
pub fn post_queued_completion_status(state: &mut dyn Receiving, (port, count, key, overlapped): (Handle, Number, Number, Va)) -> Result<Answer, Halt> {
    let Some(port) = state.port_of(port) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)) };
    post(state, port, Packet { key: key.0, overlapped: overlapped.get(), status: Status::Success, count: count.0 })?;
    Ok(Answer::new(TRUE))
}

/// 知らせを受けられなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    NoPort,
    TimedOut,
    Alerted,
    Abandoned,
}

type Received = Result<Step<Wait, Waiting>, Halt>;

/// 失敗を書いて答える: 消す所を 0 にしてから最後のエラーと FALSE。
fn refuse(state: &mut dyn Receiving, want: Want, refusal: Refusal) -> Received {
    let (error, key) = match (refusal, want) {
        (Refusal::NoPort, _) => (WinError::INVALID_HANDLE, None),
        (Refusal::TimedOut, _) => (WinError::TIMED_OUT, None),
        (Refusal::Alerted, _) => (WinError::IO_COMPLETION, None),
        (Refusal::Abandoned, Want::One { key, .. }) => (WinError::ABANDONED_WAIT, Some(key)),
        (Refusal::Abandoned, Want::Many { .. }) => (WinError::ABANDONED_WAIT, None),
    };
    let first = match want {
        Want::One { overlapped, .. } => Some(overlapped),
        Want::Many { removed, .. } => (refusal != Refusal::NoPort).then_some(removed),
    };
    for at in [first, key].into_iter().flatten() {
        state.write(at, &0u32.to_le_bytes())?;
    }
    Ok(Step::Done(Answer::fail(error, FALSE)))
}

/// 受けた知らせを書いて答える。複数を受けるなら、ポートに残る知らせも入る分だけ受ける。
fn deliver(state: &mut dyn Receiving, Waiting { port, want }: Waiting, packet: Packet) -> Received {
    let failure = match want {
        Want::One { count, key, overlapped } => {
            for (at, value) in [(count, packet.count), (key, packet.key), (overlapped, packet.overlapped)] {
                state.write(at, &value.to_le_bytes())?;
            }
            packet.status.error()
        }
        Want::Many { entries, room, removed } => {
            let mut taken = vec![packet];
            let more = usize::clamped(room.saturating_sub(1));
            if let Some(entry) = state.ports().ports.get_mut(&port) {
                taken.extend(entry.packets.drain(..more.min(entry.packets.len())));
            }
            let bytes: Vec<u8> = taken.iter().flat_map(|packet| [packet.key, packet.overlapped, packet.status.code(), packet.count]).flat_map(u32::to_le_bytes).collect();
            state.write(entries, &bytes)?;
            state.write(removed, &u32::clamped(taken.len()).to_le_bytes())?;
            None
        }
    };
    show(state, port)?;
    Ok(Step::Done(match failure {
        Some(error) => Answer::fail(error, FALSE),
        None => Answer::new(TRUE),
    }))
}

/// ポート `handle` に知らせを求め、無ければ `millis` の間待つ。
fn receive(state: &mut dyn Receiving, handle: Handle, want: Want, (millis, alertable): (Millis, bool)) -> Received {
    let Some(port) = state.port_of(handle) else { return refuse(state, want, Refusal::NoPort) };
    let thread = state.thread();
    let before = state.ports().workers.get(&thread).map(|worker| worker.port);
    let (packet, woken) = state.ports().ask(thread, port);
    for woken in woken {
        state.wake(woken)?;
    }
    if let Some(before) = before {
        show(state, before)?;
    }
    if let Some(packet) = packet {
        return deliver(state, Waiting { port, want }, packet);
    }
    if millis.0 == 0 && !alertable {
        state.ports().runs(thread);
        return refuse(state, want, Refusal::TimedOut);
    }
    let clock = state.clock();
    let deadline = crate::wait::calls::deadline_after(clock.periods, clock.now, millis.0);
    let signal = state.signal()?;
    // 待たないなら並ばない (積まれた手続きがあるかを確かめるだけ)。
    if millis.0 != 0
        && let Some(entry) = state.ports().ports.get_mut(&port)
    {
        entry.waiters.push(thread);
    }
    Ok(Step::Ask(Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline, alertable }, Waiting { port, want }))
}

/// 待ちが解けた後で答える。
fn woken(state: &mut dyn Receiving, waiting: Waiting, woken: Woken) -> Received {
    let thread = state.thread();
    match woken {
        Woken::Signaled(_) => match state.ports().handed.remove(&thread) {
            Some(Handed::Packet(packet)) => deliver(state, waiting, packet),
            Some(Handed::Abandoned) => refuse(state, waiting.want, Refusal::Abandoned),
            None => Err(Halt::Broken(Broken::State("起こされたスレッドに渡された知らせが無い"))),
        },
        Woken::TimedOut => {
            // 並ばずに確かめただけなら、ここで動き出す。
            if !state.ports().leave(thread, waiting.port) {
                state.ports().runs(thread);
            }
            refuse(state, waiting.want, Refusal::TimedOut)
        }
        Woken::Alerted => {
            state.ports().alerted(thread);
            refuse(state, waiting.want, Refusal::Alerted)
        }
        Woken::Refused => Err(Halt::Exhausted(kome::Resource::Objects)),
        Woken::All => Err(Halt::Broken(Broken::State("一つの合図の待ちが全ての合図で解けた"))),
    }
}

/// `GetQueuedCompletionStatus(port, count, key, overlapped, millis)`。
pub struct GetQueuedCompletionStatus;

impl Operation for GetQueuedCompletionStatus {
    type Args = (Handle, Va, Va, Va, Millis);
    type State<'a> = &'a mut dyn Receiving;
    type Ask = Wait;
    type Next = Waiting;

    /// # 契約
    /// - 後: 知らせを一つ受けて転送量と鍵と OVERLAPPED を書く。失敗した転送の知らせはそのエラーで FALSE。期限までに無ければ OVERLAPPED を NULL にして WAIT_TIMEOUT、待つ間にポートが閉じれば ERROR_ABANDONED_WAIT_0 @test(a_posted_packet_is_received) @test(sake::guests iocp::the_default_host_matches_windows)
    fn start(state: &mut dyn Receiving, (port, count, key, overlapped, millis): (Handle, Va, Va, Va, Millis)) -> Received {
        receive(state, port, Want::One { count, key, overlapped }, (millis, false))
    }

    fn resume(state: &mut dyn Receiving, waiting: Waiting, reply: Woken) -> Received {
        woken(state, waiting, reply)
    }
}

/// `GetQueuedCompletionStatusEx(port, entries, room, removed, millis, alertable)`。
pub struct GetQueuedCompletionStatusEx;

impl Operation for GetQueuedCompletionStatusEx {
    type Args = (Handle, Va, DataLength, Va, Millis, Bool32);
    type State<'a> = &'a mut dyn Receiving;
    type Ask = Wait;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: `room` が 0 なら ERROR_INVALID_PARAMETER
    /// - 後: 知らせを `room` 個まで受けて OVERLAPPED_ENTRY の並びと数を書き TRUE。待つ間に積まれた手続きを呼べば WAIT_IO_COMPLETION で FALSE @test(a_posted_packet_is_received) @test(sake::guests iocp::the_default_host_matches_windows)
    fn start(state: &mut dyn Receiving, (port, entries, room, removed, millis, alertable): (Handle, Va, DataLength, Va, Millis, Bool32)) -> Received {
        if room.0 == 0 {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        }
        receive(state, port, Want::Many { entries, room: room.0, removed }, (millis, alertable.0 != 0))
    }

    fn resume(state: &mut dyn Receiving, waiting: Waiting, reply: Woken) -> Received {
        woken(state, waiting, reply)
    }
}
