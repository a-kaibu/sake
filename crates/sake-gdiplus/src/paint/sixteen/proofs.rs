//! 粗い色への塗りの、全ての値についての性質。

use super::{Cover, cover, drawn, laid_coarse, run_column, spread};

/// 散らした値はビットの数に収まり、切り捨てた値かその次の値。透明な色は下の色を増やさず、不透明な色はそのまま残る。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_spread_steps() {
    let (value, step): (u8, u8) = (kani::any(), kani::any());
    kani::assume(step < 8);
    let (five, six) = (spread(value, step, 5), spread(value, step, 6));
    assert!(five == value >> 3 || five == (value >> 3) + 1 && five < 32);
    assert!(six == value >> 2 || six == (value >> 2) + 1 && six < 64);
    let (color, under): (u8, u8) = (kani::any(), kani::any());
    assert!(laid_coarse(0, u32::from(under)) <= u32::from(under));
    assert!(laid_coarse(0xff00_0000 | u32::from(color), u32::from(under)) == u32::from(color));
}

/// 透明でない画素は必ず書き、透明な画素を書くのは、番地を 8 バイトずつ分けた相手が半透明のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_drawn_pairs() {
    let (colors, half): ([u32; 5], u8) = (kani::any(), kani::any());
    let address = u32::from(half) * 2;
    let at: usize = kani::any();
    kani::assume(at < colors.len());
    let written = drawn(&colors, address, at);
    if cover(colors[at]) != Cover::Clear {
        assert!(written);
    } else if written {
        let ahead = (address / 2 + at as u32) % 4;
        let other = if ahead % 2 == 0 { at + 1 } else { at.wrapping_sub(1) };
        assert!(colors.get(other).is_some_and(|color| cover(*color) == Cover::Partial));
    }
}

/// 列は並びの中で 1 ずつ進む。奇数の並びの終わりだけが始めの列 + 2 になる。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_scattered_runs() {
    let (len, at, first): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(at < len);
    let column = run_column(len, at, first);
    if len % 2 == 1 && at == len - 1 {
        assert!(column == first.wrapping_add(2));
    } else {
        assert!(column.wrapping_sub(first) == at);
    }
}
