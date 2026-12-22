//! ビットマップの模様のブラシの証明。

use super::wrap;

/// 模様の中の位置: 任意の 16 ビットの装置の座標・原点・大きさ (255 以下) で、模様の中に入り、原点からの差とは大きさの倍数だけ違う。
/// 一つ右の画素は次の位置か先頭。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn gdi_tile_wrap() {
    let (at, origin, size): (u16, i16, u8) = kani::any();
    let (at, origin, size) = (u32::from(at), i32::from(origin), u32::from(size));
    kani::assume(size > 0);
    let inside = wrap(at, origin, size);
    assert!(inside < size);
    assert_eq!((i64::from(at) - i64::from(origin) - i64::from(inside)) % i64::from(size), 0);
    assert_eq!(wrap(at + 1, origin, size), if inside + 1 == size { 0 } else { inside + 1 });
}
