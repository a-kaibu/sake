//! 電源の状態 (kernel32 の `GetSystemPowerStatus`)。
//!
//! sake の機械は電池を持たない。Windows の CI の電池の無い機械で測った値 (guest/procinfo.golden の power) を書く: 交流で動き
//! (1)、電池の旗は 128 (システムに電池が無い)、残量は 255 (分からない)、節約の印は 0、残り時間と満充電の時間は -1。

#[cfg(test)]
mod tests;

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::word::TRUE;

/// `SYSTEM_POWER_STATUS` の値。
const STATUS: [u8; 12] = [1, 128, 255, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];

/// `GetSystemPowerStatus(SYSTEM_POWER_STATUS の出力先)`。
///
/// # 契約
/// - 拒む: 書けない出力先 (0 を含む) は扱わない使い方
/// - 後: 電池の無い機械の状態を書いて TRUE で、最後のエラーは変えない @test(a_machine_without_a_battery) @test(sake::guests procinfo::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_system_power_status(mut guest: Guest<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    guest.write(out, &STATUS)?;
    Ok(Answer::new(TRUE))
}
