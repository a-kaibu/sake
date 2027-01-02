//! `SymGetSymFromAddr64`。IMAGEHLP_SYMBOL64 に書く。動きは guest/dbgsymaddr.golden。

use sake_num::{Absent, OrAbsent, host_len};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};

use super::{FLAG_EXPORT, Found, found};
use crate::symbols::{Debugging, guest};

/// 欄の位置: Address、Size、Flags、MaxNameLength、Name。SizeOfStruct は読まない。
const ADDRESS: u32 = 8;
const SIZE: u32 = 16;
const FLAGS: u32 = 20;
const ROOM: u32 = 24;
const NAME: u32 = 28;

/// 名前の入れ物に書くもの。
#[derive(Debug, PartialEq, Eq)]
struct Copied {
    /// 先頭から書くバイト。
    head: Vec<u8>,
    /// 別に 0 を書く位置 (入れ物の大きさ 0 のとき)。
    zero_at: Option<usize>,
    /// 最後のエラー。
    error: WinError,
}

/// 大きさ `room` の入れ物への名前の写し。名前より大きければ 0 で終え、そうでなければ入る分だけ写して
/// ERROR_INSUFFICIENT_BUFFER。大きさ 0 は、先頭と名前の長さの位置に 0 を書いて成功する。
///
/// # 契約
/// - 後: 上のとおり @test(the_name_fits_the_room)
fn copied(name: &[u8], room: usize) -> Copied {
    if room == 0 {
        return Copied { head: vec![0], zero_at: Some(name.len()), error: WinError::SUCCESS };
    }
    if name.len() < room {
        let head = [name, &[0]].concat();
        return Copied { head, zero_at: None, error: WinError::SUCCESS };
    }
    let head = name.get(..room).absent(Absent::PastEnd, name).to_vec();
    Copied { head, zero_at: None, error: WinError::INSUFFICIENT_BUFFER }
}

/// `SymGetSymFromAddr64(プロセス, 番地, ずれ, IMAGEHLP_SYMBOL64)`: 番地の前の一番近い export のシンボル。
///
/// # 契約
/// - 拒む: [`super::sym_from_addr`] の像と名前の拒むもの
/// - 後: 始めていない・像に無い・前にシンボルが無いは [`super::sym_from_addr`] と同じ失敗。あれば Address・Size・Flags と名前を書いて TRUE
///   @test(sake::guests dbgsymaddr::the_default_host_matches_windows) @test(the_name_fits_the_room)
///
/// # Errors
///
/// 上の拒むものと、触れない番地。
pub fn sym_get_sym_from_addr64<D: Debugging>(mut state: D, (process, address, displacement, symbol): (Handle, LargeInteger, Va, Va)) -> Result<Answer, Halt> {
    let Found { at, size, name, .. } = match found(&mut state, process, address, displacement)? {
        Ok(found) => found,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let mut memory = guest(&mut state);
    let [room] = memory.words(symbol.wrapping_add(ROOM))?;
    memory.write(symbol.wrapping_add(ADDRESS), &u64::from(at).to_le_bytes())?;
    memory.write_words(symbol.wrapping_add(SIZE), &[size])?;
    memory.write_words(symbol.wrapping_add(FLAGS), &[FLAG_EXPORT])?;
    let Copied { head, zero_at, error } = copied(&name, host_len(room));
    let place = symbol.wrapping_add(NAME);
    memory.write(place, &head)?;
    if let Some(offset) = zero_at.and_then(sake_num::len32) {
        memory.write(place.wrapping_add(offset), &[0])?;
    }
    Ok(Answer::fail(error, 1))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_winapi::error::WinError;

    use super::copied;

    proptest! {
        /// 入れ物を一つずつ埋める遅い写しと比べる。
        #[test]
        fn the_name_fits_the_room(name in proptest::collection::vec(1_u8.., 1..20), room in 0_usize..24) {
            let mut buffer = vec![0x2a_u8; 40];
            let answer = copied(&name, room);
            for (slot, byte) in buffer.iter_mut().zip(&answer.head) {
                *slot = *byte;
            }
            if let Some(at) = answer.zero_at {
                *buffer.get_mut(at).unwrap() = 0;
            }
            let mut model = vec![0x2a_u8; 40];
            let mut full = name.clone();
            full.push(0);
            for (index, slot) in model.iter_mut().enumerate().take(room) {
                if let Some(byte) = full.get(index) {
                    *slot = *byte;
                }
            }
            if room == 0 {
                *model.first_mut().unwrap() = 0;
                *model.get_mut(name.len()).unwrap() = 0;
            }
            prop_assert_eq!(buffer, model);
            prop_assert_eq!(answer.error == WinError::SUCCESS, room == 0 || name.len() < room);
        }
    }
}
