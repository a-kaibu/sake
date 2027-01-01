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
