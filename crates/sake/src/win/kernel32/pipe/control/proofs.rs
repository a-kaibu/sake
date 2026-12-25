//! 名前付きのパイプの読み方と作りのビットの性質。Windows 実機との照合は guest/npmessage.c・guest/npname.c の縦断試験。

use super::{kind, mode_of, way};
use crate::win::kernel32::pipe::Family;
use crate::win::kernel32::pipe::link::Side;

/// 読み方と待ち方のビットは 0 から 3 だけで、設定にして戻すと同じになる。作りのビットは、端・区切り・計算機の三つだけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn named_pipe_modes() {
    let value: u32 = kani::any();
    match mode_of(value) {
        Some(mode) => assert_eq!(way(mode), value),
        None => assert!(value > 3),
    }
    let (server, message, local): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let family = Family { number: kani::any(), message, local, inward: kani::any(), outward: kani::any(), most: kani::any(), patience: kani::any() };
    let bits = kind(if server { Side::Server } else { Side::Client }, family);
    assert_eq!((bits & 1 != 0, bits & 4 != 0, bits & 8 != 0, bits & !13), (server, message, local, 0));
}
