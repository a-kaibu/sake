//! `PolyRectangle` を本物と比べる。

use super::*;
use super::pictures::{ask_image, canvas};

/// 地を塗り直して輪郭を一つ描き、読み戻す。
fn outline(talk: &mut Talk<'_>, [first, blank, context]: [u32; 3], (left, top, width, height): (i16, i16, u16, u16)) {
    let request = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
    talk.send(request);
    let request = talk.request(67, 0).u32(first).u32(context).i16(left).i16(top).u16(width).u16(height);
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
}

fn outlines(talk: &mut Talk<'_>) {
    // 白の地の GC、xor の線の GC (cap-style は Butt と NotLast)。
    let (first, [blank, butt, open]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1], [6, 0x0000_FF00, 0]]);
    // ふつうの形、幅や高さが無いか 1 の形、端をはみ出る形、角が 16 bit で回り込む形。
    let shapes: [(i16, i16, u16, u16); 9] = [(5, 5, 20, 12), (7, 7, 0, 9), (7, 7, 9, 0), (7, 7, 0, 0), (7, 7, 1, 1), (-4, -4, 12, 50), (10, 10, 100, 100), (30, 3, 32767, 5), (3, 30, 5, 65535)];
    for context in [butt, open] {
        for shape in shapes {
            outline(talk, [first, blank, context], shape);
        }
    }
    // 切り抜きの長方形が一つのときと二つのとき、角が切り抜きの内と外の形。
    for clips in [&[(3_i16, 3_i16, 30_u16, 30_u16)][..], &[(0, 0, 15, 40), (20, 0, 20, 40)]] {
        let mut request = talk.request(59, 0).u32(butt).i16(0).i16(0);
        for &(left, top, width, height) in clips {
            request = request.i16(left).i16(top).u16(width).u16(height);
        }
        talk.send(request);
        for shape in shapes {
            outline(talk, [first, blank, butt], shape);
        }
    }
    // 重なる二つと、長さの合わない要求。
    let both = talk.request(67, 0).u32(first).u32(butt).i16(2).i16(2).u16(20).u16(20).i16(12).i16(2).u16(20).u16(20);
    let short = talk.request(67, 0).u32(first).u32(butt).i16(1).i16(1);
    shown(talk, first, both);
    talk.send(short);
}

/// 要求を送って、描いた地を読み戻す。
fn shown(talk: &mut Talk<'_>, first: u32, request: Request) {
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
}

#[test]
fn thin_rectangles_match_xvfb() {
    compare(Order::Little, outlines);
    compare(Order::Big, outlines);
}

/// 点の並びを一本の折れ線で描く要求。`mode` が 1 なら前の点からの座標。
fn joined(talk: &Talk<'_>, mode: u8, (drawable, context): (u32, u32), points: &[(i16, i16)]) -> Request {
    points.iter().fold(talk.request(65, mode).u32(drawable).u32(context), |request, &(x, y)| request.i16(x).i16(y))
}

/// 開いた折れ線、閉じた折れ線、点が一つか二つの折れ線、同じ点の続く折れ線。切り抜きが無いとき、一つのとき、二つのとき。
fn lines(talk: &mut Talk<'_>) {
    let (first, [blank, butt, open]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1], [6, 0x0000_FF00, 0]]);
    let shapes: [&[(i16, i16)]; 9] = [
        &[],
        &[(5, 5)],
        &[(5, 5), (5, 5)],
        &[(3, 3), (20, 9)],
        &[(3, 3), (20, 9), (7, 30), (38, 12)],
        &[(4, 4), (25, 6), (10, 28), (4, 4)],
        &[(4, 4), (25, 4), (25, 4), (4, 4)],
        &[(-9, 7), (60, 25), (12, -8)],
        &[(30, 30), (10, 35), (30, 30)],
    ];
    for clips in [&[][..], &[(3_i16, 3_i16, 30_u16, 30_u16)], &[(0, 0, 15, 40), (20, 0, 20, 40)]] {
        if !clips.is_empty() {
            for context in [butt, open] {
                let mut request = talk.request(59, 0).u32(context).i16(0).i16(0);
                for &(left, top, width, height) in clips {
                    request = request.i16(left).i16(top).u16(width).u16(height);
                }
                talk.send(request);
            }
        }
        for context in [butt, open] {
            for points in shapes {
                let request = joined(talk, 0, (first, context), points);
                redrawn(talk, [first, blank], request);
            }
            // 前の点からの座標。16 bit を超える和は、描き方で回り込むかが変わる。
            let request = joined(talk, 1, (first, context), &[(5, 5), (20, 3), (-8, 25), (32767, 32767), (32767, 32767), (3, 3)]);
            redrawn(talk, [first, blank], request);
        }
    }
    // 無い座標の読み方。
    let request = joined(talk, 2, (first, butt), &[(1, 1)]);
    talk.send(request);
}

/// 地を塗り直してから要求を送り、地を読み戻す。
fn redrawn(talk: &mut Talk<'_>, [first, blank]: [u32; 2], request: Request) {
    let clear = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
    talk.send(clear);
    shown(talk, first, request);
}

#[test]
fn thin_lines_match_xvfb() {
    compare(Order::Little, lines);
    compare(Order::Big, lines);
}
