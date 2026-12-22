//! UuidCreateSequential の時刻と UUID の性質。Windows 実機との照合は guest/uuid.c の縦断試験。

use super::{GREGORIAN, NIL, TICKS, Ticks, needs, sequential};

/// 任意の取り置きと任意の二つの今 (時計が戻っても) で、渡す時刻は必ず増える。
#[kani::proof]
#[kani::unwind(1)]
fn rpc_ticks_only_grow() {
    let (next, left, first, second): (u64, u64, u64, u64) = kani::any();
    let most = u64::MAX - GREGORIAN - 4 * TICKS;
    kani::assume(next < most && left <= TICKS && first < most && second < most);
    let mut ticks = Ticks { next, end: next + left };
    let earlier = ticks.take(first);
    let later = ticks.take(second);
    assert!(next <= earlier && earlier < later);
    assert!(ticks.next <= ticks.end && ticks.end - ticks.next < TICKS);
}

/// 任意の 60 ビットの時刻と任意の元で、版は 1、番地は組の印を持ち、時刻は読み戻せる。元の変種は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn rpc_sequential_uuid() {
    let ticks: u64 = kani::any();
    let node: [u8; 16] = kani::any();
    let id = sequential(ticks, node);
    let [t0, t1, t2, t3, t4, t5, t6, t7, s0, _, n0, ..] = id;
    assert_eq!(t7 >> 4, 1);
    assert_eq!(n0 & 1, 1);
    assert_eq!(s0, node[8]);
    assert_eq!(u64::from_le_bytes([t0, t1, t2, t3, t4, t5, t6, t7 & 0x0F]), ticks & 0x0FFF_FFFF_FFFF_FFFF);
}

/// 任意の 16 バイトの UUID が [`NIL`] と同じなのは、全てのバイトが 0 のときだけ。
#[kani::proof]
#[kani::unwind(17)]
fn rpc_nil_uuid() {
    let id: [u8; 16] = kani::any();
    assert_eq!(needs::equality(&id, &NIL), u32::from(u128::from_le_bytes(id) == 0));
}
