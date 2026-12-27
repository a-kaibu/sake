//! RAWINPUT の並びの性質。Windows 実機との照合は guest/rawmsg.c の縦断試験。

use sake_host::Button;
use sake_input_core::key::{Scan, Vk};

use super::{Origin, Raw, button_flags, wheel_flags};

/// 全ての動きとキーで: 大きさは種類で決まり、機器のハンドルと付け足しの値は出したもので決まり、中身は渡した値。
#[kani::proof]
#[kani::unwind(4)]
fn raw_data_layout() {
    let extra: u32 = kani::any();
    let origin = if kani::any() { Origin::Device } else { Origin::Sent(extra) };
    let carried = if origin == Origin::Device { 0 } else { extra };
    let (dx, dy): (i32, i32) = (kani::any(), kani::any());
    let delta: i16 = kani::any();
    let mouse = Raw::Mouse { origin, buttons: wheel_flags(delta), dx, dy };
    assert!(mouse.origin() == origin);
    let words = mouse.words();
    assert!(words[0] == 0 && words[1] == 40 && (words[2] == 0) == (origin != Origin::Device) && words[3] == 0);
    assert!(words[4] == 0 && words[5] & 0xFFFF == 0x400 && (words[5] >> 16) as u16 == delta as u16 && words[6] == 0);
    assert!(words[7] as i32 == dx && words[8] as i32 == dy && words[9] == carried);
    let down: bool = kani::any();
    let scan = Scan { code: kani::any(), extended: kani::any() };
    let vk = Vk(kani::any());
    let words = Raw::Key { origin, vk, scan, down }.words();
    assert!(words[0] == 1 && words[1] == 32 && (words[2] == 0) == (origin != Origin::Device) && words[3] == 0);
    assert!(words[4] & 0xFFFF == u32::from(scan.code) && (words[4] >> 16) & 1 == u32::from(!down) && (words[4] >> 17) == u32::from(scan.extended));
    assert!(words[5] == u32::from(vk.0) << 16 && words[6] == if down { 0x100 } else { 0x101 } && words[7] == carried);
    for (button, base) in [(Button::Left, 1), (Button::Right, 4), (Button::Middle, 16)] {
        assert!(button_flags(button, true) == base && button_flags(button, false) == base * 2);
    }
}
