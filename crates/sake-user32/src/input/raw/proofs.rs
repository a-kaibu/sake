//! 生の入力の登録の受け方と RAWINPUT の並びの性質。Windows 実機との照合は guest/rawinput.c・guest/rawmsg.c の縦断試験。

use super::{Registering, Registration, handle, registering};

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
