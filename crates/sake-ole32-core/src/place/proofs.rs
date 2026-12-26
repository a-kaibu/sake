//! 流れの位置の計算の Kani ハーネス。

use super::{Origin, Place, block_bytes};

/// 流れの読めるバイト数と、動かした後の位置: 任意の位置・大きさ・頼まれた数・起点・移動量で、読む所は終わりを越えず、動いた位置は
/// 64 ビットで足した値と同じで、表せない位置と知らない起点だけを拒む。
#[kani::proof]
#[kani::unwind(1)]
fn ole_stream_places() {
    let (at, size, count, origin): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let by: i32 = kani::any();
    let place = Place { at, size };
    let len = place.readable(count);
    assert!(len <= count);
    assert!(len == 0 || u64::from(at) + u64::from(len) <= u64::from(size));
    assert!(len == count || u64::from(at) + u64::from(len) >= u64::from(size));
    let base = match origin {
        0 => 0,
        1 => at,
        2 => size,
        3.. => {
            assert_eq!(place.moved(Origin(origin), by), None);
            return;
        }
    };
    let to = i64::from(base) + i64::from(by);
    match place.moved(Origin(origin), by) {
        Some(moved) => assert_eq!(i64::from(moved), to),
        None => assert!(to < 0 || to > i64::from(u32::MAX)),
    }
}

/// 任意の大きさで、ブロックは 1 バイト以上のちょうどの大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn ole_stream_blocks() {
    let size: u32 = kani::any();
    assert!(block_bytes(size) == size || (size == 0 && block_bytes(size) == 1));
}
