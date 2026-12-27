//! 旗の欄の取り出し。

#[cfg(kani)]
mod proofs;

/// waveOutOpen の旗の知らせ方の欄 (CALLBACK_TYPEMASK)。
pub const CALLBACK_TYPE: u32 = 0x0007_0000;
/// MCI の旗の MCI_WAIT。
pub const WAIT: u32 = 0x0000_0002;

/// waveOutOpen の旗の知らせ方。
///
/// # 契約
/// - 後: 知らせ方の欄だけ @kani(winmm_flag_fields)
#[must_use]
pub const fn callback_type(flags: u32) -> u32 {
    flags & CALLBACK_TYPE
}

/// MCI の命令の旗の、待ち方の他。
///
/// # 契約
/// - 後: MCI_WAIT だけを下ろした旗 @kani(winmm_flag_fields)
#[must_use]
pub const fn without_wait(flags: u32) -> u32 {
    flags & !WAIT
}
