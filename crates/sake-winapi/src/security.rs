//! SECURITY_ATTRIBUTES (nLength・lpSecurityDescriptor・bInheritHandle) の読み方 (CreateFileA や名前付きのオブジェクトを作る関数が受け取る)。
//!
//! Windows 実機の CreateFileA は記述子が NULL なら nLength (0・12・100) と bInheritHandle (0・1) に関わらず NULL の属性と同じに開く
//! (guest/filesec.golden)。継承の印は、作ったハンドルの印にする。

#[cfg(test)]
mod tests;

use crate::cases::CoreCase;
use crate::guest::Guest;
use crate::portable::SecurityIn;
use crate::step::Halt;
use crate::word::Word;

/// 属性 `security` の継承の印。NULL の属性は継承しない。
///
/// # 契約
/// - 拒む: 読めない属性、NULL でない記述子、0 と 1 の他の継承の印
/// - 後: 継承の印 (他は NULL の属性と同じに扱ってよい) @test(the_inherit_flag_is_read_at_both_widths) @test(sake::guests filesec::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn inherits(mut guest: Guest<'_>, security: SecurityIn) -> Result<bool, Halt> {
    if security.is_null() {
        return Ok(false);
    }
    let refused = |case: CoreCase| Halt::Refused(case.into());
    // 32 ビットは {nLength, lpSecurityDescriptor, bInheritHandle} が 4 バイトずつ、x64 は記述子が 8 バイト目から 8 バイト、継承の印が 16 バイト目。
    let mut bytes = [0u8; 24];
    let size = match security.width() {
        Word::Narrow => 12,
        Word::Wide => 24,
    };
    let read = bytes.get_mut(..size).ok_or(refused(CoreCase::UnreadableSecurityAttributes))?;
    match guest.read_into(security.at(), read) {
        Ok(()) => {}
        Err(Halt::Fault(_)) => return Err(refused(CoreCase::UnreadableSecurityAttributes)),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(other),
    }
    let (descriptor, [i0, i1, i2, i3]) = match (security.width(), bytes) {
        (Word::Narrow, [_, _, _, _, d0, d1, d2, d3, i0, i1, i2, i3, ..]) => (u64::from(u32::from_le_bytes([d0, d1, d2, d3])), [i0, i1, i2, i3]),
        (Word::Wide, [_, _, _, _, _, _, _, _, d0, d1, d2, d3, d4, d5, d6, d7, i0, i1, i2, i3, ..]) => (u64::from_le_bytes([d0, d1, d2, d3, d4, d5, d6, d7]), [i0, i1, i2, i3]),
    };
    if descriptor != 0 {
        return Err(refused(CoreCase::SecurityDescriptorGiven));
    }
    match u32::from_le_bytes([i0, i1, i2, i3]) {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(refused(CoreCase::InheritFlagNotZeroOrOne)),
    }
}
