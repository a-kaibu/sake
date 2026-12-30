//! fd_set (数と番号の列) の読み方と `__WSAFDIsSet`。Windows 実機 (guest/winselect.golden) で測った。

use sake_winapi::args::SocketHandle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::FdSetAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Ws2_32Case;

/// 読む集合の大きさの上限。
const LARGEST_SET: u32 = 4096;

/// 幅 `width` の fd_set の `index` 番目のソケットの位置。64 ビットは数の後に詰め物があり、番号は 8 バイト。
///
/// # 契約
/// - 後: 32 ビットは 4 + 4i、64 ビットは 8 + 8i @test(members_follow_the_count)
#[must_use]
pub const fn member_at(width: Word, index: u32) -> u32 {
    match width {
        Word::Narrow => index.saturating_mul(4).saturating_add(4),
        Word::Wide => index.saturating_mul(8).saturating_add(8),
    }
}

/// fd_set `set` の番号。NULL は無し。
///
/// # Errors
///
/// 読めない集合と 4096 を超える数は扱わない。
pub fn read_set(guest: &mut Guest<'_>, set: FdSetAt) -> Result<Vec<u32>, Halt> {
    let (set, width) = (set.at(), set.width());
    if set.get() == 0 {
        return Ok(Vec::new());
    }
    let mut word = |at: Va| refuse_fault(guest.read::<4>(at), Ws2_32Case::SocketBadPointer).map(u32::from_le_bytes);
    let count = word(set)?;
    if count > LARGEST_SET {
        return Err(Halt::Refused(Ws2_32Case::LargeSocketSet.into()));
    }
    let mut sockets = Vec::new();
    for index in 0..count {
        sockets.push(match width {
            Word::Narrow => word(set.wrapping_add(member_at(width, index)))?,
            Word::Wide => {
                let at = set.wrapping_add(member_at(width, index));
                if word(at.wrapping_add(4))? != 0 {
                    return Err(Halt::Refused(Ws2_32Case::WideSocketNumber.into()));
                }
                word(at)?
            }
        });
    }
    Ok(sockets)
}

/// `__WSAFDIsSet(ソケット, 集合)`。集合に番号があれば 1、無ければ 0。
///
/// # Errors
///
/// [`read_set`] の扱わない使い方。
pub fn is_set(mut guest: Guest<'_>, (socket, set): (SocketHandle, FdSetAt)) -> Result<Answer, Halt> {
    let sockets = read_set(&mut guest, set)?;
    Ok(Answer::new(u32::from(sockets.contains(&socket.0))))
}

#[cfg(test)]
mod tests {
    use super::{Word, member_at};
    use proptest::prelude::{prop_assert_eq, proptest};

    proptest! {
        #[test]
        fn members_follow_the_count(index in 0u32..4096) {
            prop_assert_eq!(member_at(Word::Narrow, index), 4u32.wrapping_add(index.wrapping_mul(4)));
            prop_assert_eq!(member_at(Word::Wide, index), 8u32.wrapping_add(index.wrapping_mul(8)));
        }
    }
}
