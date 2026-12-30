//! fd_set (数と番号の列) の読み方と `__WSAFDIsSet`。Windows 実機 (guest/winselect.golden) で測った。

use sake_winapi::args::SocketHandle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Ws2_32Case;

/// 読む集合の大きさの上限。
const LARGEST_SET: u32 = 4096;

/// fd_set `set` の番号。NULL は無し。
///
/// # Errors
///
/// 読めない集合と 4096 を超える数は扱わない。
pub fn read_set(guest: &mut Guest<'_>, set: Va) -> Result<Vec<u32>, Halt> {
    if set.get() == 0 {
        return Ok(Vec::new());
    }
    let mut word = |at: Va| refuse_fault(guest.read::<4>(at), Ws2_32Case::SocketBadPointer).map(u32::from_le_bytes);
    let count = word(set)?;
    if count > LARGEST_SET {
        return Err(Halt::Refused(Ws2_32Case::LargeSocketSet.into()));
    }
    let mut sockets = Vec::new();
    let mut at = set;
    for _ in 0..count {
        at = at.wrapping_add(4);
        sockets.push(word(at)?);
    }
    Ok(sockets)
}

/// `__WSAFDIsSet(ソケット, 集合)`。集合に番号があれば 1、無ければ 0。
///
/// # Errors
///
/// [`read_set`] の扱わない使い方。
pub fn is_set(mut guest: Guest<'_>, (socket, set): (SocketHandle, Va)) -> Result<Answer, Halt> {
    let sockets = read_set(&mut guest, set)?;
    Ok(Answer::new(u32::from(sockets.contains(&socket.0))))
}
