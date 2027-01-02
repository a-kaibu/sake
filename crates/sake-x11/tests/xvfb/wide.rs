//! 幅のある実線の線分と長方形の画素を本物と比べる。

use super::*;
use super::pictures::{ask_image, canvas, change};

fn clear(talk: &mut Talk<'_>, [first, blank]: [u32; 2]) {
    let request = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
    talk.send(request);
}

/// 中ほどから `reach` だけ先へ線分を一本描いて読み戻す。
fn spoke(talk: &mut Talk<'_>, [first, blank, context]: [u32; 3], reach: (i16, i16)) {
    clear(talk, [first, blank]);
    let request = talk.request(66, 0).u32(first).u32(context).i16(19).i16(21).i16(19_i16.wrapping_add(reach.0)).i16(21_i16.wrapping_add(reach.1));
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
}

fn rectangles(talk: &mut Talk<'_>, [first, blank, context]: [u32; 3]) {
    clear(talk, [first, blank]);
    let mut request = talk.request(67, 0).u32(first).u32(context);
    for [x, y, width, height] in [[3, 6, 20, 13], [9, 30, 0, 7], [25, 8, 11, 0], [30, 30, 0, 0], [20, 22, 2, 3], [-3, -3, 12, 12], [30, 14, 3, 30]] {
        request = request.i16(x).i16(y).i16(width).i16(height);
    }
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
}

fn wide(talk: &mut Talk<'_>) {
    let (first, [blank, context]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1]]);
    for width in [1, 2, 3, 4, 7, 12] {
        change(talk, context, 4, width);
        // cap-style の NotLast・Butt・Projecting。
        for cap in [0, 1, 3] {
            change(talk, context, 6, cap);
            for reach in [(0, 0), (12, 0), (-12, 0), (0, 11), (0, -11), (8, 8), (-8, 8), (13, 5), (5, 13), (-11, 3), (-3, -11), (17, -2), (1, 0), (1, 1), (2, 7), (-7, -2), (16, 15), (-1, 9)] {
                spoke(talk, [first, blank, context], reach);
            }
            rectangles(talk, [first, blank, context]);
        }
    }
    // xor で重なる所と、GC の join-style の写し。
    change(talk, context, 7, 0);
    clear(talk, [first, blank]);
    let mut request = talk.request(66, 0).u32(first).u32(context);
    for [x, y, to, below] in [[2, 2, 36, 30], [36, 2, 2, 30], [0, 16, 39, 16], [20, 0, 20, 39]] {
        request = request.i16(x).i16(y).i16(to).i16(below);
    }
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
}

#[test]
fn wide_segments_and_rectangles_match_xvfb() {
    compare(Order::Little, wide);
    compare(Order::Big, wide);
}
