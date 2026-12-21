//! DISPLAY_DEVICEA の欄の検査。Windows 実機との照合は guest/deskname.c の縦断試験。

use super::{ADAPTER, BODY, Device, MONITOR, field_byte};

/// 二つの装置のどの文字列も終わりの 0 を含めて欄に収まる: 各欄の最後のバイトは 0、旗の欄は旗の値で、名前は `\\.\DISPLAY1` で始まる。
#[kani::proof]
#[kani::unwind(1)]
fn display_device_fields() {
    let device: &Device = if kani::any() { &ADAPTER } else { &MONITOR };
    assert!(device.name.len() < 32 && device.text.len() < 128 && device.id.len() < 128 && device.key.len() < 128);
    let at: usize = kani::any();
    kani::assume(at < BODY);
    let byte = field_byte(device, at);
    if matches!(at, 31 | 159 | 291 | 419) {
        assert_eq!(byte, 0);
    }
    if at >= 160 && at < 164 {
        assert_eq!(byte, (device.flags >> (8 * (at - 160))) as u8);
    }
    if at < 12 {
        assert_eq!(byte, br"\\.\DISPLAY1"[at]);
    }
}
