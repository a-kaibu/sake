//! テクセルの番号の Kani の証明。

use super::Address;

/// 長さ `len` で、写した番号は内に在り、内の番号は変わらない。端で止める番号は近い側の端、繰り返す番号は隣の番号の写しと繋がる。
fn stays_inside(index: i32, len: i32) {
    let (here, held) = (Address::Wrap.index(index, len), Address::Clamp.index(index, len));
    let inside = 0..len;
    assert!(inside.contains(&here) && inside.contains(&held));
    assert!(!inside.contains(&index) || (here == index && held == index));
    assert!(index >= 0 || held == 0);
    assert!(index < len || held == len - 1);
    if index < i32::MAX {
        assert!(Address::Wrap.index(index + 1, len) == if here == len - 1 { 0 } else { here + 1 });
    }
}

/// 2 の冪の長さの端 (1 と 16384) と間の長さで、どの番号でも内に写る。
#[kani::proof]
#[kani::unwind(6)]
fn d3d9_address_stays_inside() {
    let index: i32 = kani::any();
    for len in [1, 2, 1024, 2048, 16384] {
        stays_inside(index, len);
    }
}

/// 2 の冪でない長さで、両側へ 32768 番までのどの番号でも内に写る。
#[kani::proof]
#[kani::unwind(4)]
fn d3d9_address_stays_inside_uneven() {
    let index = i32::from(kani::any::<i16>());
    for len in [240, 720, 1280] {
        stays_inside(index, len);
    }
}
