//! 筆の色の、全ての値についての性質。

use super::{Samples, Stretch, Tiling, between, dense_alpha};

/// 全て塗れば色のまま、塗らなければ 0 で、塗る標本が増えても減らない。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_shared_color() {
    let (value, count): (u8, u32) = (kani::any(), kani::any());
    let full = if kani::any() { 32 } else { 64 };
    kani::assume(count < full);
    let part = |count: u32| Samples { count, full }.share(u32::from(value));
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
    let tiling = Tiling { folded, once: false };
    let (Some(here), Some(next)) = (tiling.place(at, length), tiling.place(at + 1, length)) else { panic!("繰り返す並べ方で画素が無い") };
    assert!(here < length && next < length);
    assert!(here.abs_diff(next) == 1 || length == 1 || if folded { here == next } else { here == length - 1 && next == 0 });
    let once = Tiling { folded, once: true }.place(at, length);
    assert!(once == if (0..i64::from(length)).contains(&at) { u32::try_from(at).ok() } else { None });
}

/// 描く位置は、描く幅・切る範囲・絵の三つの範囲の全てに入り、三つに入る位置は必ず描く。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_printed_spans() {
    let (from, count, limit): (i64, u64, u32) = (kani::any(), kani::any(), kani::any());
    let clip: Option<(i64, i64)> = kani::any();
    kani::assume(count <= u64::from(u32::MAX));
    let span = Stretch { from, count }.within(clip.map(|(first, last)| first..last), limit);
    let at: u32 = kani::any();
    let place = i64::from(at);
    let drawn = place >= from && place < from.saturating_add_unsigned(count);
    let kept = clip.is_none_or(|(first, last)| (first..last).contains(&place));
    assert!(span.contains(&at) == (drawn && kept && at < limit));
}
