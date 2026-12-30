//! ゲストのメモリの語の読み出しと、長さの書き戻し。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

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
