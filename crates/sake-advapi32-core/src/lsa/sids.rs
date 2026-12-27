//! ゲストの SID の読み取り。

#[cfg(test)]
mod tests;

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::sid::{Head, size, valid};

/// `at` の SID のバイト。版か部分の数が正しくなければ `None`。
///
/// # 契約
/// - 拒む: 正しくない SID は `None`
/// - 後: 部分の数の分まで読む @test(a_sid_is_read_to_its_last_part)
///
/// # Errors
///
/// 読めなければ [`Halt::Fault`]。
pub fn read_sid(guest: &mut Guest<'_>, at: Va) -> Result<Option<Vec<u8>>, Halt> {
    let [revision, count] = guest.read(at)?;
    if !valid(Head { revision, count }) {
        return Ok(None);
    }
    let mut sid = vec![0; sake_num::host_len(size(count))];
    guest.read_into(at, &mut sid)?;
    Ok(Some(sid))
}
