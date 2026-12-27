//! ゲストのメモリの長い読み出しと、長さの書き戻し。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

/// 一度に読むバイトの数。読めない番地で止まる前に、大きな入れ物を取らない。
const STEP: usize = 0x1_0000;

/// `at` から `len` バイトを読む。
pub(super) fn read(guest: &mut Guest<'_>, at: Va, len: usize) -> Result<Vec<u8>, Halt> {
    let mut bytes = Vec::new();
    let mut next = at.get();
    while bytes.len() < len {
        let size = len.saturating_sub(bytes.len()).min(STEP);
        let mut chunk = vec![0; size];
        guest.read_into(Va::new(next), &mut chunk)?;
        bytes.extend(chunk);
        next = next.wrapping_add(sake_num::len32(size).ok_or(Halt::Exhausted(kome::Resource::HostMemory))?);
    }
    Ok(bytes)
}

/// `at` の 32 ビットの語を読む。
pub(super) fn word(guest: &mut Guest<'_>, at: Va) -> Result<u32, Halt> {
    Ok(u32::from_le_bytes(guest.read::<4>(at)?))
}

/// 長さ `value` を 32 ビットにする。
pub(super) fn word_of(value: usize) -> Result<u32, Halt> {
    sake_num::len32(value).ok_or(Halt::Exhausted(kome::Resource::HostMemory))
}

/// `at` に長さ `value` を書く。
pub(super) fn put_length(guest: &mut Guest<'_>, at: Va, value: usize) -> Result<(), Halt> {
    let value = word_of(value)?;
    guest.write(at, &value.to_le_bytes())
}
