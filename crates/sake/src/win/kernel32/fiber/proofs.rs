//! ファイバーのフラグの読み方とスタックの大きさの決め方。切り替えの順・スレッド環境の欄・FLS・スタックの置き方と、Windows 実機との照合は guest/fiber.c の縦断試験。

use super::{Act, Floats, Standing, converts, deleting, is_fiber, keeps_floats, left_floats, reverts, sizes, switching};
use crate::pe::StackSizes;
use crate::win::api::{FALSE, TRUE};
use crate::win::error::WinError;

#[kani::proof]
#[kani::unwind(1)]
fn fiber_flags() {
    let flags: u32 = kani::any();
    match keeps_floats(flags) {
        Some(true) => assert_eq!(flags, 1),
        Some(false) => assert_eq!(flags, 0),
        None => assert!(flags > 1),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn fiber_stack_sizes() {
    let image = StackSizes { reserve: kani::any(), commit: kani::any() };
    let (commit, reserve): (u32, u32) = (kani::any(), kani::any());
    let made = sizes(image, commit, reserve);
    assert_eq!(made.reserve, if reserve == 0 { image.reserve } else { reserve });
    assert_eq!(made.commit, if commit == 0 { image.commit } else { commit });
}

#[kani::proof]
#[kani::unwind(1)]
fn fiber_conversion() {
    let current: Option<u32> = kani::any();
    let flags: u32 = kani::any();
    let known = flags <= 1;
    match converts(current, flags) {
        Ok(keeps) => assert!(known && current.is_none() && keeps == (flags == 1)),
        Err(error) if known => assert!(error == WinError::ALREADY_FIBER && current.is_some()),
        Err(error) => assert!(error == WinError::INVALID_PARAMETER),
    }
    match reverts(current) {
        Ok(record) => assert!(current == Some(record) && is_fiber(current) == TRUE),
        Err(error) => assert!(error == WinError::ALREADY_THREAD && current.is_none() && is_fiber(current) == FALSE),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn fiber_acts() {
    let standing = match kani::any::<u8>() {
        0 => Standing::Current,
        1 => Standing::Ready,
        2 => Standing::Elsewhere,
        _ => Standing::Ended,
    };
    let (switch, delete) = (switching(standing), deleting(standing));
    assert_eq!(switch == Act::Go, standing == Standing::Ready);
    assert_eq!(switch == Act::Myself, standing == Standing::Current);
    assert_eq!(delete == Act::Myself, standing == Standing::Current);
    assert_eq!(delete == Act::Refuse, standing == Standing::Elsewhere);
    assert!(switch != Act::Go || delete == Act::Go);
}

#[kani::proof]
#[kani::unwind(1)]
fn fiber_floats() {
    let kept: Option<Floats> = if kani::any() { Some(Floats { x87: kani::any(), sse: kani::any() }) } else { None };
    let now = Floats { x87: kani::any(), sse: kani::any() };
    let left = left_floats(kept, now);
    assert_eq!(left.is_some(), kept.is_some());
    assert!(left.is_none_or(|floats| floats == now));
}
