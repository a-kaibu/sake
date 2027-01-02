//! バッファの能力の旗。

#[cfg(test)]
mod tests;

/// DSBCAPS_PRIMARYBUFFER。
const PRIMARYBUFFER: u32 = 0x1;
/// DSBCAPS_LOCHARDWARE。
const LOCHARDWARE: u32 = 0x4;
/// DSBCAPS_LOCSOFTWARE。
const LOCSOFTWARE: u32 = 0x8;
/// DSBCAPS_LOCDEFER。
const LOCDEFER: u32 = 0x4_0000;

/// 旗 `flags` で作ったバッファの GetCaps の旗。
///
/// # 契約
/// - 後: DSBCAPS_LOCSOFTWARE を足す。一次バッファからは DSBCAPS_LOCHARDWARE を外す (実機 guest/dsdesc.golden)。置き場所を後で決める (LOCDEFER) 二次バッファの旗は、再生しても変わらない (実機 guest/dsoundalg.golden) @test(sake::guests dsoundalg::the_default_host_matches_windows) @test(prop_only_the_location_bits_change) @test(sake::guests dsdesc::the_default_host_matches_windows) @kani(dsound_caps_flags)
#[must_use]
pub const fn caps_flags(flags: u32) -> u32 {
    if flags & PRIMARYBUFFER != 0 {
        flags & !LOCHARDWARE | LOCSOFTWARE
    } else if flags & LOCDEFER != 0 {
        flags
    } else {
        flags | LOCSOFTWARE
    }
}
