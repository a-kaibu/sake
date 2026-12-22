//! HID の GUID の並びの性質。Windows 実機との照合は guest/netmisc.c の縦断試験。

use super::INTERFACE;

/// メモリの並びは {4D1E55B2-F16F-11CF-88CB-001111000030} の語と半語 (リトルエンディアン) とバイトの並び。
#[kani::proof]
#[kani::unwind(9)]
fn hid_interface_guid() {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = INTERFACE;
    assert!(u32::from_le_bytes([a, b, c, d]) == 0x4D1E_55B2);
    assert!(u16::from_le_bytes([e, f]) == 0xF16F);
    assert!(u16::from_le_bytes([g, h]) == 0x11CF);
    assert!(u64::from_be_bytes([i, j, k, l, m, n, o, p]) == 0x88CB_0011_1100_0030);
}
