//! 破線の画素と `SetDashes` を本物と比べる。

use super::*;
use super::pictures::{ask_image, canvas};

fn dashes(talk: &mut Talk<'_>, context: u32, offset: u16, lengths: &[u8]) {
    let count = u16::try_from(lengths.len()).unwrap_or_default();
    let request = talk.request(58, 0).u32(context).u16(offset).u16(count).padded(lengths);
    talk.send(request);
}

fn change(talk: &mut Talk<'_>, context: u32, bit: u32, value: u32) {
    let request = talk.request(56, 0).u32(context).u32(1 << bit).u32(value);
    talk.send(request);
}

/// 地を塗り直して、折れ線・線分・長方形を描いて読み戻す。
fn drawn(talk: &mut Talk<'_>, [first, blank, context]: [u32; 3]) {
    let clear = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
    talk.send(clear);
    let mut request = talk.request(65, 0).u32(first).u32(context);
    for (x, y) in [(1, 1), (30, 4), (36, 35), (5, 20), (1, 1)] {
        request = request.i16(x).i16(y);
    }
    talk.send(request);
    let mut request = talk.request(66, 0).u32(first).u32(context);
    for [x, y, to, below] in [[0, 25, 39, 25], [0, 27, 39, 38], [20, 0, 20, 39], [38, 38, -5, 10], [10, 12, 10, 12]] {
        request = request.i16(x).i16(y).i16(to).i16(below);
    }
    talk.send(request);
    let mut request = talk.request(67, 0).u32(first).u32(context);
    for [x, y, width, height] in [[3, 6, 20, 13], [9, 30, 0, 7], [25, 8, 11, 0]] {
        request = request.i16(x).i16(y).i16(width).i16(height);
    }
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
}

fn styles(talk: &mut Talk<'_>) {
    let (first, [blank, context, copied]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1], [6, 0x0000_FF00, 1]]);
    change(talk, context, 3, 0x0000_1234);
    let lists: [(u16, &[u8]); 5] = [(0, &[4, 4]), (3, &[1]), (100, &[5, 2, 1]), (0, &[3, 3, 7, 1]), (65535, &[9, 2])];
    for style in [1, 2] {
        change(talk, context, 5, style);
        // 始めの並び。
        drawn(talk, [first, blank, context]);
        for (offset, list) in lists {
            dashes(talk, context, offset, list);
            drawn(talk, [first, blank, context]);
        }
        // 終わりの点を描かない cap-style。
        change(talk, context, 6, 0);
        drawn(talk, [first, blank, context]);
        change(talk, context, 6, 1);
        // dashes と dash-offset の属性。
        change(talk, context, 21, 2);
        change(talk, context, 20, 1);
        drawn(talk, [first, blank, context]);
        // CopyGC は並びと位置を写す。
        let request = talk.request(57, 0).u32(context).u32(copied).u32((1 << 20) | (1 << 21) | (1 << 5));
        talk.send(request);
        drawn(talk, [first, blank, copied]);
    }
    // xor で重なる所。
    change(talk, context, 0, 6);
    drawn(talk, [first, blank, context]);
    dashes(talk, context, 0, &[]);
    dashes(talk, context, 0, &[3, 0]);
    dashes(talk, 0x200, 0, &[3]);
    change(talk, context, 21, 0);
    change(talk, context, 5, 3);
}

#[test]
fn dashed_lines_match_xvfb() {
    compare(Order::Little, styles);
    compare(Order::Big, styles);
}
