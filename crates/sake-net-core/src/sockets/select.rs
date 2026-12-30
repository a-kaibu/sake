//! `select`。集合の扱いは [`crate::winsock::select`]、ソケットが読める・書けるかは通信の表。Windows 実機
//! (guest/winselect.golden) で測った残りの規則:
//! - 集合が一つも無いか全て空なら WSAEINVAL、ソケットでない番号があれば WSAENOTSOCK で、集合は変えない。
//! - 待っている間に閉じた、読む集合だけのソケットは、読めるとして返る。

use sake_core::end::Broken;
use sake_kernel32_core::handles::{Handle, SocketKey};
use sake_save::Save;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::FdSetAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Step, refuse_fault};

use super::blocking::{Blocking, Flow, Tried, blocking};
use super::waiting::{Call, Waiting};
use super::listed::{member_at, read_set};
use super::failed;
use crate::cases::Ws2_32Case;
use crate::socket::Lookup;
use crate::winsock::select::{Interest, Listed, SETS, Timeval, deadline};

blocking!(
    /// `select(無視する数, 読む集合, 書く集合, 例外の集合, 期限)`。
    Select, (Number, FdSetAt, FdSetAt, FdSetAt, Va), select
);

/// 見ているソケット。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Member {
    socket: u32,
    key: SocketKey,
    wanted: Interest,
}

/// 呼び出しの集合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Selection {
    /// 読む・書く・例外の集合の番地 (NULL は無い)。
    sets: [FdSetAt; 3],
    /// 呼び出したときの各集合の番号 (重なりは無い)。
    listed: Listed,
    members: Vec<Member>,
    /// 期限 (ナノ秒)。無ければ待ち続ける。
    until: Option<u64>,
}

fn select(state: &mut Blocking<'_>, (_, read, write, except, timeout): (Number, FdSetAt, FdSetAt, FdSetAt, Va)) -> Result<Flow, Halt> {
    let sets = [read, write, except];
    let listed = Listed { read: read_set(&mut state.guest, read)?, write: read_set(&mut state.guest, write)?, except: read_set(&mut state.guest, except)? };
    let mut members = Vec::new();
    for (socket, wanted) in listed.members() {
        match state.winsock.find(socket)? {
            Ok(key) => members.push(Member { socket, key, wanted }),
            Err(error) => return Ok(Step::Done(failed(error))),
        }
    }
    let Some(&Member { socket, key, .. }) = members.first() else { return Ok(Step::Done(failed(WinError::WSA_INVALID))) };
    let until = if timeout.get() == 0 {
        None
    } else {
        let [a, b, c, d, e, f, g, h] = refuse_fault(state.guest.read::<8>(timeout), Ws2_32Case::SocketBadPointer)?;
        let parts = Timeval { seconds: i32::from_le_bytes([a, b, c, d]), micros: i32::from_le_bytes([e, f, g, h]) };
        Some(deadline(state.now, parts).ok_or(Halt::Refused(Ws2_32Case::NegativeTimeout.into()))?)
    };
    state.run(Waiting { socket, key, call: Call::Select(Selection { sets, listed, members, until }) })
}

/// ソケット `member` の今の答え。閉じていれば、読む集合だけのソケットは読める。
fn answered(state: &mut Blocking<'_>, member: Member) -> Result<Interest, Halt> {
    let Member { socket, key, wanted } = member;
    let handle = Handle(socket);
    let held = state.winsock.held(handle);
    if !matches!(state.winsock.table.lookup(handle, held), Lookup::Open(open) if open == key) {
        if wanted.write || wanted.except {
            return Err(Halt::Refused(Ws2_32Case::SocketHandleClosed.into()));
        }
        return Ok(wanted);
    }
    let (transport, _) = state.winsock.traits(key)?;
    let owner = state.winsock.owner(key);
    Ok(wanted.met(state.winsock.machine.readiness(owner, transport, state.now)))
}

/// 一度確かめる。
pub(super) fn selecting(state: &mut Blocking<'_>, selection: Selection) -> Result<Tried, Halt> {
    let mut met = Vec::new();
    for &member in &selection.members {
        met.push((member.socket, answered(state, member)?));
    }
    let ready = met.iter().any(|&(_, met)| met != Interest::default());
    if !ready && selection.until.is_none_or(|until| state.now < until) {
        return Ok(Tried::wait(Call::Select(selection)));
    }
    let (chosen, total) = selection.listed.chosen(&met);
    for (set, out) in SETS.into_iter().zip(selection.sets) {
        let (out, width) = (out.at(), out.width());
        if out.get() == 0 {
            continue;
        }
        let mut bytes = Vec::new();
        for &socket in chosen.of(set) {
            match width {
                Word::Narrow => bytes.extend_from_slice(&socket.to_le_bytes()),
                Word::Wide => bytes.extend_from_slice(&u64::from(socket).to_le_bytes()),
            }
        }
        let count = u32::try_from(chosen.of(set).len()).map_err(|_| Halt::Broken(Broken::State("集合の数")))?;
        refuse_fault(state.guest.write(out, &count.to_le_bytes()), Ws2_32Case::SocketBadPointer)?;
        if !bytes.is_empty() {
            refuse_fault(state.guest.write(out.wrapping_add(member_at(width, 0)), &bytes), Ws2_32Case::SocketBadPointer)?;
        }
    }
    Ok(Tried::done(Answer::fail(WinError::SUCCESS, total)))
}

/// 呼んだスレッドが起きる時刻: 期限と、例外の集合の接続が断られる時刻の早い方。
pub(super) fn wakes_at(state: &Blocking<'_>, selection: &Selection) -> Option<u64> {
    let mut at = selection.until;
    for &Member { key, wanted, .. } in &selection.members {
        if wanted.except {
            let owner = state.winsock.owner(key);
            if let Some(refused) = state.winsock.machine.refusal_after(owner, state.now) {
                at = Some(at.into_iter().fold(refused, u64::min));
            }
        }
    }
    at
}
