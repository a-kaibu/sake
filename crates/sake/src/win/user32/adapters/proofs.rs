//! DISPLAY_DEVICEA の欄の検査。Windows 実機との照合は guest/deskname.c の縦断試験。

use super::{ADAPTER, BODY, Device, MONITOR, body};

/// 二つの装置のどの文字列も終わりの 0 を含めて欄に収まり、旗の欄と隣の欄を侵さない。無い装置の欄は全て 0。
#[kani::proof]
#[kani::unwind(421)]
fn display_device_fields() {
    let at: usize = kani::any();
    kani::assume(at < BODY);
    assert_eq!(body(None)[at], 0);
    let device: &Device = if kani::any() { &ADAPTER } else { &MONITOR };
    assert!(device.name.len() < 32 && device.text.len() < 128 && device.id.len() < 128 && device.key.len() < 128);
    let bytes = body(Some(device));
    let (field, start): (&[u8], usize) = match at {
        0..32 => (device.name, 0),
        32..160 => (device.text, 32),
        160..164 => (&device.flags.to_le_bytes(), 160),
        164..292 => (device.id, 164),
        _ => (device.key, 292),
    };
    assert_eq!(bytes[at], field.get(at - start).copied().unwrap_or(0));
}
