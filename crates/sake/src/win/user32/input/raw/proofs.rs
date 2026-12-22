//! 生の入力の登録の受け方と RAWINPUT の並びの性質。Windows 実機との照合は guest/rawinput.c・guest/rawmsg.c の縦断試験。

use super::{Origin, Raw, Registering, Registration, button_flags, handle, registering, wheel_flags};
use crate::host::{Button, Scan, Vk};

/// 全ての組で: 置く登録は知っている旗だけを持ち、RIDEV_DEVNOTIFY は残らず、受け手はあるか NULL で、INPUTSINK には受け手がある。
/// 頁 0 と、頁全体でない使い道 0 は置かない。除くのは受け手の無い RIDEV_REMOVE だけ。
#[kani::proof]
#[kani::unwind(1)]
fn raw_registration_rules() {
    let page: u16 = kani::any();
    let usage: u16 = kani::any();
    let flags: u32 = kani::any();
    let target: u32 = kani::any();
    let exists: bool = kani::any();
    let answer = registering(page, usage, flags, target, exists);
    if flags & 0x8000 != 0 {
        assert!(answer == Ok(Registering::BadFlags));
    }
    match answer {
        Ok(Registering::Put(Registration { flags: kept, target: to })) => {
            assert!(kept & !0x0130 == 0 && kept == flags & !0x2000 && to == target);
            assert!(page != 0 && (usage != 0 || flags & 0x30 == 0x20));
            assert!(target == 0 || exists);
            assert!(flags & 0x100 == 0 || target != 0);
            assert!(kept & 0x30 != 0x30 || (page == 1 && (usage == 2 || usage == 6)));
        }
        Ok(Registering::Remove) => assert!(flags & 1 != 0 && target == 0 && page != 0),
        Ok(Registering::BadFlags | Registering::Refused) | Err(_) => {}
    }
    kani::cover!(matches!(answer, Ok(Registering::Put(_))), "置く");
    kani::cover!(answer == Ok(Registering::Refused), "拒む");
}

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

/// 全ての番号で: ハンドルは 0 でなく、下の 31 ビットの違う番号のハンドルは違う。
#[kani::proof]
#[kani::unwind(1)]
fn raw_handles() {
    let (one, two): (u64, u64) = (kani::any(), kani::any());
    assert!(handle(one) != 0);
    if one & 0x7FFF_FFFF != two & 0x7FFF_FFFF {
        assert!(handle(one) != handle(two));
    }
}
