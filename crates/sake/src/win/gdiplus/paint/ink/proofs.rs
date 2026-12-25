//! 筆の色の、全ての値についての性質。

use super::{between, dense_alpha, laid_at, shared_color};

/// 全て塗れば色のまま、塗らなければ 0 で、塗る標本が増えても減らない。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_shared_color() {
    let (value, count): (u8, u32) = (kani::any(), kani::any());
    let full = if kani::any() { 32 } else { 64 };
    kani::assume(count < full);
    let part = |count: u32| shared_color(u32::from(value), count, full);
    assert!(part(full) == u32::from(value) && part(0) == 0);
    assert!(part(count) <= part(count + 1) && part(count) <= u32::from(value));
}

/// 混ぜた値は、線と地の値の間にある。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_mesh_shades() {
    let (fore, back): (u8, u8) = (kani::any(), kani::any());
    let within = |value: u8| fore.min(back) <= value && value <= fore.max(back);
    assert!(within(between(fore, back, 64)) && within(between(fore, back, 234)) && within(dense_alpha(fore, back)));
}

/// 並べた絵の画素はいつも絵の中にあり、隣の画素は絵の中で隣か、折り返す端か、次の絵の始まり。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_tiled_places() {
    let (at, length, folded): (i8, u8, bool) = (kani::any(), kani::any(), kani::any());
    kani::assume(length != 0 && length < 8);
    let (at, length) = (i64::from(at), u32::from(length));
    let (Some(here), Some(next)) = (laid_at(at, length, (folded, false)), laid_at(at + 1, length, (folded, false))) else { panic!("繰り返す並べ方で画素が無い") };
    assert!(here < length && next < length);
    assert!(here.abs_diff(next) == 1 || length == 1 || if folded { here == next } else { here == length - 1 && next == 0 });
    let once = laid_at(at, length, (folded, true));
    assert!(once == if (0..i64::from(length)).contains(&at) { u32::try_from(at).ok() } else { None });
}
