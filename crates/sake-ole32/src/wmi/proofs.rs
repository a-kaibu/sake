//! WMI のオブジェクトの答える面の証明。Windows 実機との照合は guest/wmi.c の縦断試験。

use super::{Face, IID_IUNKNOWN, Thing, face, own};

/// 任意のオブジェクトと 16 バイトの IID で: 自分の IID には必ず自分を返し、他の種類の IID には返さない。IUnknown に自分を
/// 返すのは、代理でない物だけ。
#[kani::proof]
#[kani::unwind(17)]
fn ole32_wmi_faces() {
    let (thing, other): (Thing, Thing) = (kani::any(), kani::any());
    assert_eq!(face(thing, own(thing)), Face::Itself);
    if core::mem::discriminant(&thing) != core::mem::discriminant(&other) {
        assert_eq!(face(thing, own(other)), Face::Refused);
    }
    let proxy = matches!(thing, Thing::Services | Thing::Rows { .. });
    assert_eq!(face(thing, IID_IUNKNOWN), if proxy { Face::Unmeasured } else { Face::Itself });
    let iid: [u8; 16] = kani::any();
    if face(thing, iid) == Face::Itself {
        assert!(iid == thing.iid() || iid == IID_IUNKNOWN);
    }
}
