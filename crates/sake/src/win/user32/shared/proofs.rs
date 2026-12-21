//! 子の面の場所の証明。

use super::run;

/// 一切れの中のどの画素も、子の (x, y) と親の (offset + (x, y)) が両方の面の中の同じ点で、一切れの外の子の画素は親の面の外。
#[kani::proof]
#[kani::unwind(1)]
fn user_shared_run() {
    let side = || i64::from(kani::any::<u8>() & 0x0F);
    let (size, root_size) = ((side(), side()), (side(), side()));
    let place = || i64::from(kani::any::<i8>() >> 2);
    let offset = (place(), place());
    let (x, y) = (side(), side());
    kani::assume(x < size.0 && y < size.1);
    let (rx, ry) = (offset.0 + x, offset.1 + y);
    let inside = rx >= 0 && ry >= 0 && rx < root_size.0 && ry < root_size.1;
    let at = y * size.0 + x;
    match run(size, offset, root_size, y) {
        Some(found) => {
            let held = at >= found.child && at < found.child + found.len;
            assert_eq!(held, inside);
            if held {
                assert_eq!(found.root + (at - found.child), ry * root_size.0 + rx);
            }
        }
        None => assert!(!inside),
    }
}
