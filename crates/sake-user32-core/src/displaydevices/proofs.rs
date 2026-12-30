//! 画面の装置の列挙の証明。Windows 実機との照合は guest/enumdev.c の縦断試験。

use super::{ADAPTER, Asked, MONITOR, MONITOR_INTERFACE, device, filled};
use sake_kernel32_core::encoding::Encoding;

/// 装置があるのは、知っている名の番号 0 だけ。旗 1 は DeviceID だけ、旗 2 は画面の装置の StateFlags だけを変え、他のビットは何も
/// 変えない。任意の番号と旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_display_device() {
    let (index, flags): (u32, u32) = kani::any();
    let which: u8 = kani::any();
    let asked = match which {
        0 => Asked::Adapters,
        1 => Asked::Monitors,
        _ => Asked::Unknown,
    };
    let found = device(asked, index, flags);
    assert_eq!(found.is_some(), index == 0 && which <= 1);
    let Some(found) = found else { return };
    let (base, interface) = if which == 0 { (ADAPTER, 0) } else { (MONITOR, MONITOR_INTERFACE.len()) };
    assert_eq!((found.name.as_ptr(), found.string.as_ptr(), found.key.as_ptr()), (base.name.as_ptr(), base.string.as_ptr(), base.key.as_ptr()));
    assert_eq!(found.state, base.state | if which == 0 && flags & 2 != 0 { 0x0090_0000 } else { 0 });
    assert_eq!(found.id.len(), if flags & 1 != 0 { interface } else { base.id.len() });
}

/// 埋める長さは cb と構造体の大きさを超えず、A 版では欄の終わりで、次の欄は cb に収まらない。任意の cb。
#[kani::proof]
#[kani::unwind(8)]
fn user_display_filled() {
    let size: u32 = kani::any();
    assert_eq!(filled(Encoding::Wide, size), if size < 840 { size } else { 840 });
    let end = filled(Encoding::Ansi, size);
    let next = match end {
        0 => 4,
        4 => 36,
        36 => 164,
        164 => 168,
        168 => 296,
        296 => 424,
        _ => {
            assert_eq!(end, 424);
            u32::MAX
        }
    };
    assert!(end <= size && (size < next || end == 424));
}
