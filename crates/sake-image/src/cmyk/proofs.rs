//! CMYK の変換の Kani の証明。

use super::{curved, eighth, lane, linear, low, settled, straight};

/// 曲線の値は、隣り合う二つの段の間にある。
#[kani::proof]
#[kani::unwind(1)]
fn curves_stay_between_their_steps() {
    let (value, here, next): (u16, u16, u16) = kani::any();
    let place = u64::from(value) - u64::from(value >> 8);
    kani::assume(place >> 8 < 255);
    let shown = curved(|at| u64::from(if at == place >> 8 { here } else { next }), value);
    assert!(shown >= u64::from(here.min(next)) && shown <= u64::from(here.max(next)));
}

/// まっすぐな表は 0 と 65535 の両端に着き、下がらない。補間の和の両端も同じ所に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn straight_steps_reach_both_ends() {
    let step: u16 = kani::any();
    kani::assume(step < 1023);
    let at = u64::from(step);
    assert!(straight(at) < straight(at + 1) && linear(at) < linear(at + 1));
    assert!((straight(0), straight(1023), straight(1024)) == (0, 65535, 0));
    assert!((linear(0), linear(1023), linear(1024)) == (0, 65535, 0));
    assert!((settled(0, straight), settled(0xffff << 16, straight)) == (0, 65535));
    assert!((eighth(0), eighth(65535), eighth(65534)) == (0, 255, 254));
    let value: u16 = kani::any();
    assert!(low(u64::from(value) | 0xabcd_0000) == value);
    assert!(lane(4) == 4 && lane(255) == 255);
}
