//! CreateNamedPipe の引数の性質。

use super::{Asked, Refused, refused, tells_existing};

/// 通る引数は、向きがあり、知っているビットだけで、メッセージの読み方がメッセージのパイプにあり、数が 1 から 255 のもの。
#[kani::proof]
#[kani::unwind(1)]
fn named_pipe_arguments() {
    let (open, mode, most): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let known = open & !0xC10C_0003 == 0 && mode < 16;
    let right = known && open & 3 != 0 && mode & 6 != 2 && (1..=255).contains(&most);
    let expected = if !right {
        Some(Refused::Parameter)
    } else if open & 0x0100_0000 != 0 {
        Some(Refused::Privilege)
    } else {
        None
    };
    assert!(refused(Asked { open, mode, most }) == expected);
    let how: u32 = kani::any();
    assert!(tells_existing(how) == match how { 1..=3 => Some(false), 4 => Some(true), _ => None });
}
