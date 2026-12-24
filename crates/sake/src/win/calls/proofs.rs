//! ゲストの ReadFile から呼ぶ、終端時の転送内容の範囲と、RDTSC の値の時計への従い方。

use super::{completed_read_prefix, time_stamp_count};
use kome::Instant;
use crate::end::{Broken, End};

/// 範囲: ReadFile の終端処理に渡った 0..32 バイト、任意の転送量と成否。失敗時は書かず、成功時は転送量の長さの同じ先頭を選ぶ。ゲストメモリの書込み、カーネルの要求量、C のバッファ変換を除く。
#[kani::proof]
#[kani::unwind(1)]
fn file_read_completion_selects_only_reported_prefix() {
    let payload: [u8; 32] = kani::any();
    let bytes: usize = kani::any();
    let done: u32 = kani::any();
    let failed: bool = kani::any();
    kani::assume(bytes <= payload.len());
    let input = &payload[..bytes];
    let result = completed_read_prefix(input, done, failed);
    if failed {
        assert!(matches!(result, Ok(None)));
    } else if u64::from(done) > u64::try_from(bytes).unwrap() {
        assert!(matches!(result, Err(End::Broken(Broken::State(_)))));
    } else {
        let prefix = result.unwrap().unwrap();
        assert_eq!(u64::try_from(prefix.len()).unwrap(), u64::from(done));
        assert_eq!(prefix.as_ptr(), input.as_ptr());
    }
}

/// RDTSC の値は時刻のナノ秒 (1 GHz の刻み) で、時刻が進めば減らない。
#[kani::proof]
#[kani::unwind(1)]
fn time_stamp_follows_the_clock() {
    let (a, b): (u64, u64) = (kani::any(), kani::any());
    kani::assume(a <= b);
    assert_eq!(time_stamp_count(Instant::from_nanos(a)), a);
    assert!(time_stamp_count(Instant::from_nanos(a)) <= time_stamp_count(Instant::from_nanos(b)));
}
