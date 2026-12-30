//! 通し番号から作る版 4 の GUID (CoCreateGuid と rpcrt4 の UuidCreate が返す値)。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::Ole32Case;
use crate::guid::calls::{E_INVALIDARG, S_OK, put};

/// SplitMix64 の一段。
///
/// # 契約
/// - 後: `state` を黄金比の定数だけ進めた値を混ぜた 64 ビット (異なる `state` は異なる値) @test(guids_are_version_4_and_differ)
const fn mix(state: u64) -> u64 {
    let mut z = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 通し番号 `serial` の GUID の 16 バイト。
///
/// # 契約
/// - 後: 番号を混ぜた 128 ビットの、Data3 の上位 4 ビットを版 4、Data4[0] の上位 2 ビットを変種 0b10 にしたもの (番号ごとに違う) @kani(ole_guid_version) @test(guids_are_version_4_and_differ)
#[must_use]
pub fn guid(serial: u64) -> [u8; 16] {
    let low = mix(serial.wrapping_mul(2));
    let high = mix(serial.wrapping_mul(2).wrapping_add(1));
    let mut bytes = [0u8; 16];
    let (first, second) = bytes.split_at_mut(8);
    first.copy_from_slice(&low.to_le_bytes());
    second.copy_from_slice(&high.to_le_bytes());
    if let Some(version) = bytes.get_mut(7) {
        *version = (*version & 0x0F) | 0x40;
    }
    if let Some(variant) = bytes.get_mut(8) {
        *variant = (*variant & 0x3F) | 0x80;
    }
    bytes
}

/// `CoCreateGuid` が借りる状態。
pub struct Serial<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// これまでに渡した GUID の数。
    pub made: &'a mut u64,
}

/// `CoCreateGuid(GUID の出力先)`。Windows 実機 (guest/krkrmisc.golden): NULL は E_INVALIDARG、どちらも最後のエラーは変えない。
/// sake は記録と再生で同じ実行になるように、通し番号を混ぜた値を使う (実機の GUID は実行ごとに違うが、ゲストは値の中身に頼れない)。
///
/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: NULL は E_INVALIDARG。他は次の通し番号の GUID を書いて S_OK @test(sake::guests krkrmisc::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn co_create_guid(mut state: Serial<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let bytes = guid(*state.made);
    *state.made = state.made.wrapping_add(1);
    refuse_fault(put(&mut state.guest, out, &bytes, S_OK), Ole32Case::UnwritableOut)
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
