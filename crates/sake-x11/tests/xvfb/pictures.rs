//! pixmap の画素とカーソルの形の比較。

use super::*;

/// pixmap の形のカーソルを、誤る組と合わせて作る。
pub(super) fn shaped_cursors(talk: &mut Talk<'_>) {
    let root = talk.root;
    pixmap(talk, 1, 1, root, (16, 8));
    pixmap(talk, 2, 1, root, (16, 8));
    pixmap(talk, 3, 1, root, (8, 8));
    pixmap(talk, 4, 24, root, (16, 8));
    let [plain, same, narrow, deep] = [1, 2, 3, 4].map(|number| talk.id(number));
    for (number, source, mask, x, y) in [
        (10, plain, 0, 0, 0),
        (11, plain, same, 16, 8),
        (12, plain, same, 17, 0),
        (13, plain, same, 0, 9),
        (14, deep, 0, 0, 0),
        (15, plain, deep, 0, 0),
        (16, plain, narrow, 0, 0),
        (17, 0, 0, 0, 0),
        (18, plain, 5, 0, 0),
        (1, plain, 0, 0, 0),
    ] {
        let request = talk.request(93, 0).u32(talk.id(number)).u32(source).u32(mask).u16(0).u16(0).u16(0).u16(u16::MAX).u16(u16::MAX).u16(u16::MAX).u16(x).u16(y);
        talk.send(request);
    }
    // 作れたものは捨てられる。
    for number in [10, 11, 12] {
        on(talk, 95, number);
    }
}

/// pixmap の画素を書き、写し、読み戻す。
pub(super) fn pictures(talk: &mut Talk<'_>) {
    let root = talk.root;
    for number in [1, 2] {
        pixmap(talk, number, 24, root, (16, 8));
    }
    let (first, second) = (talk.id(1), talk.id(2));
    // 前景 0x00336699 の GC と、xor の GC。
    let request = talk.request(55, 0).u32(talk.id(3)).u32(first).u32(0x4).u32(0x0033_6699);
    talk.send(request);
    let request = talk.request(55, 0).u32(talk.id(4)).u32(first).u32(0x5).u32(6).u32(0x00FF_00FF);
    talk.send(request);
    let [plain, xor] = [3, 4].map(|number| talk.id(number));
    for drawable in [first, second] {
        let request = talk.request(70, 0).u32(drawable).u32(plain).i16(0).i16(0).u16(16).u16(8);
        talk.send(request);
    }
    let request = talk.request(70, 0).u32(first).u32(xor).i16(2).i16(1).u16(5).u16(3).i16(4).i16(2).u16(30).u16(30);
    talk.send(request);
    ask_image(talk, first, (0, 0), (16, 8), u32::MAX);
    ask_image(talk, first, (3, 2), (4, 4), 0x0000_FF00);
    // 端をはみ出る画像。
    for (context, x, y) in [(plain, 13, 6), (xor, -1, -1)] {
        let request = talk.request(72, 2).u32(first).u32(context).u16(4).u16(3).i16(x).i16(y).u8(0).u8(24).u16(0);
        let request = (1..=12_u32).fold(request, |request, pixel| request.u32(pixel.wrapping_mul(0x0001_0305)));
        talk.send(request);
    }
    ask_image(talk, first, (0, 0), (16, 8), u32::MAX);
    // 写し元をはみ出る写し、写し先をはみ出る写し、同じ pixmap の中の重なる写し。
    for (from, to, fx, fy, tx, ty, width, height) in
        [(first, second, 12, 4, 1, 1, 8, 8), (first, second, 0, 0, 12, 5, 8, 8), (first, first, 0, 0, 3, 2, 10, 5), (second, second, -2, -1, 0, 0, 6, 4)]
    {
        let request = talk.request(62, 0).u32(from).u32(to).u32(plain).i16(fx).i16(fy).i16(tx).i16(ty).u16(width).u16(height);
        talk.send(request);
    }
    ask_image(talk, first, (0, 0), (16, 8), u32::MAX);
    ask_image(talk, second, (0, 0), (16, 8), u32::MAX);
    // 誤り: 外を読む、無い drawable、知らない形式。
    ask_image(talk, first, (10, 0), (7, 1), u32::MAX);
    ask_image(talk, 5, (0, 0), (1, 1), u32::MAX);
    let request = talk.request(73, 3).u32(first).i16(0).i16(0).u16(1).u16(1).u32(u32::MAX);
    talk.send(request);
    let request = talk.request(62, 0).u32(first).u32(5).u32(plain).i16(0).i16(0).i16(0).i16(0).u16(1).u16(1);
    talk.send(request);
}

/// 要求を送って、`drawable` の左上から `size` を読み戻す。
pub(super) fn send_and_read(talk: &mut Talk<'_>, request: Request, drawable: u32, size: (u16, u16)) {
    talk.send(request);
    ask_image(talk, drawable, (0, 0), size, u32::MAX);
}

pub(super) fn ask_image(talk: &mut Talk<'_>, drawable: u32, (x, y): (i16, i16), (width, height): (u16, u16), planes: u32) {
    let request = talk.request(73, 2).u32(drawable).i16(x).i16(y).u16(width).u16(height).u32(planes);
    talk.send(request);
}

#[test]
fn shaped_cursors_match_xvfb() {
    compare(Order::Little, shaped_cursors);
    compare(Order::Big, shaped_cursors);
}

#[test]
fn pixmap_contents_match_xvfb() {
    compare(Order::Little, pictures);
    compare(Order::Big, pictures);
}

/// 深さ 1 の pixmap の画素を書き、写し、読み戻す。Bitmap の画像は深さ 24 にも前景と背景の色で置ける。
fn bits(talk: &mut Talk<'_>) {
    let root = talk.root;
    pixmap(talk, 1, 1, root, (64, 6));
    pixmap(talk, 2, 1, root, (48, 6));
    pixmap(talk, 3, 24, root, (16, 3));
    let [first, second, deep] = [1, 2, 3].map(|number| talk.id(number));
    // 前景 1・背景 0 の GC、前景 0・背景 1 の GC、深さ 24 の色の GC。
    for (number, drawable, foreground, background) in [(4, first, 1, 0), (5, first, 0, 1), (6, deep, 0x0033_6699, 0x0000_FF00)] {
        let request = talk.request(55, 0).u32(talk.id(number)).u32(drawable).u32(0xC).u32(foreground).u32(background);
        talk.send(request);
    }
    let [set, clear, colour] = [4, 5, 6].map(|number| talk.id(number));
    for (drawable, context, width) in [(first, clear, 64), (second, clear, 48)] {
        let request = talk.request(70, 0).u32(drawable).u32(context).i16(0).i16(0).u16(width).u16(6);
        talk.send(request);
    }
    let request = talk.request(70, 0).u32(first).u32(set).i16(3).i16(1).u16(40).u16(2);
    talk.send(request);
    ask_image(talk, first, (0, 0), (64, 6), u32::MAX);
    // Bitmap (左の詰め 0 と 5)、XYPixmap、ZPixmap。端をはみ出る置き場所を含む。
    let data = [0x5A_u8, 0x0F, 0xC3, 0x81, 0x33, 0x99, 0xF0, 0x18, 0x24, 0x42, 0x7E, 0xE7];
    for (format, context, left_pad, x, y) in [(0, set, 0, 1, 0), (0, clear, 5, 30, 3), (1, set, 0, 50, 2), (1, set, 3, -4, -1), (2, set, 0, 22, 4)] {
        let request = talk.request(72, format).u32(first).u32(context).u16(20).u16(3).i16(x).i16(y).u8(left_pad).u8(1).u16(0);
        let request = request.padded(&data);
        send_and_read(talk, request, first, (64, 6));
    }
    let request = talk.request(62, 0).u32(first).u32(second).u32(set).i16(5).i16(0).i16(2).i16(1).u16(44).u16(5);
    talk.send(request);
    for (format, planes) in [(1, u32::MAX), (2, u32::MAX), (1, 0), (2, 2)] {
        let request = talk.request(73, format).u32(first).i16(0).i16(0).u16(64).u16(6).u32(planes);
        talk.send(request);
    }
    ask_image(talk, second, (0, 0), (32, 6), u32::MAX);
    let request = talk.request(72, 0).u32(deep).u32(colour).u16(16).u16(3).i16(0).i16(0).u8(0).u8(1).u16(0);
    let request = request.padded(&data);
    talk.send(request);
    ask_image(talk, deep, (0, 0), (16, 3), u32::MAX);
}

#[test]
fn bitmap_contents_match_xvfb() {
    compare(Order::Little, bits);
    compare(Order::Big, bits);
}

/// 幅 0 の線分を、八分円の全部と、誤差が丁度半分になる傾きで描いて読み戻す。
/// 40×40 の pixmap と、それに描く GC を作る。GC は欄 `mask` の三つの値 (function・foreground と、もう一つ) を持つ。
/// 答えは pixmap と GC の番号。
pub(super) fn canvas<const N: usize>(talk: &mut Talk<'_>, mask: u32, inks: [[u32; 3]; N]) -> (u32, [u32; N]) {
    let root = talk.root;
    pixmap(talk, 1, 24, root, (40, 40));
    let first = talk.id(1);
    // GC の番号は 2 から。
    let mut numbers = 2..;
    let contexts = inks.map(|[function, foreground, last]| {
        let context = talk.id(numbers.next().unwrap());
        let request = talk.request(55, 0).u32(context).u32(first).u32(mask).u32(function).u32(foreground).u32(last);
        talk.send(request);
        context
    });
    (first, contexts)
}

/// GC の属性の番号 `bit` を `value` にする。
pub(super) fn change(talk: &mut Talk<'_>, context: u32, bit: u32, value: u32) {
    let request = talk.request(56, 0).u32(context).u32(1 << bit).u32(value);
    talk.send(request);
}

fn segments(talk: &mut Talk<'_>) {
    // 白の地の GC、xor の線の GC (cap-style は Butt と NotLast)。
    let (first, [blank, butt, open]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1], [6, 0x0000_FF00, 0]]);
    let reaches: [(i16, i16); 16] = [(0, 0), (8, 0), (8, 4), (6, 6), (4, 8), (0, 8), (-4, 8), (-6, 6), (-8, 4), (-8, 0), (-8, -4), (-6, -6), (-4, -8), (0, -8), (4, -8), (8, -4)];
    for context in [butt, open] {
        for (across, down) in reaches.into_iter().chain([(13, 5), (5, 13), (-11, 3), (-3, -11), (17, -2)]) {
            let request = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
            talk.send(request);
            let request = talk.request(66, 0).u32(first).u32(context).i16(20).i16(20).i16(20_i16.wrapping_add(across)).i16(20_i16.wrapping_add(down));
            talk.send(request);
            ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
        }
    }
    // 端をはみ出る線と、同じ画素を二度通る線と、長さの合わない要求。
    let request = talk.request(66, 0).u32(first).u32(butt).i16(-30).i16(-7).i16(70).i16(33).i16(5).i16(5).i16(25).i16(5).i16(25).i16(5).i16(5).i16(5);
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
    let request = talk.request(66, 0).u32(first).u32(butt).i16(1).i16(1);
    talk.send(request);
}

fn points(talk: &mut Talk<'_>) {
    let root = talk.root;
    pixmap(talk, 1, 24, root, (40, 40));
    let first = talk.id(1);
    // 白の地の GC と xor の点の GC。
    for (number, function, foreground) in [(2, 3, 0), (3, 6, 0x00FF_00FF)] {
        let request = talk.request(55, 0).u32(talk.id(number)).u32(first).u32(0x5).u32(function).u32(foreground);
        talk.send(request);
    }
    let [blank, mix] = [2, 3].map(|number| talk.id(number));
    for mode in [0, 1] {
        let request = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
        talk.send(request);
        // 同じ点の二度打ち、画の外の点、16 bit で回り込む前の点からの座標。
        let request = talk.request(64, mode).u32(first).u32(mix).i16(3).i16(4).i16(3).i16(4).i16(5).i16(6).i16(-9).i16(2).i16(100).i16(1);
        talk.send(request);
        ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
        let request = talk.request(64, mode).u32(first).u32(mix).i16(32000).i16(32000).i16(32000).i16(32000).i16(1541).i16(1541);
        talk.send(request);
        ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
    }
    let request = talk.request(64, 2).u32(first).u32(mix).i16(1).i16(1);
    talk.send(request);
}

fn polygons(talk: &mut Talk<'_>) {
    // 白の地の GC と、EvenOdd と Winding の xor の GC。
    let (first, [blank, even, winding]) = canvas(talk, 0x205, [[3, 0, 0], [6, 0x00FF_00FF, 0], [6, 0x0000_FF00, 1]]);
    // 三角形、傾いた四角形、星、同じ向きに二周する四角形、横の辺を持つ凹、はみ出る形、点が足りない形。
    let shapes: [&[(i16, i16)]; 8] = [
        &[(2, 3), (31, 9), (11, 33)],
        &[(20, 1), (37, 17), (19, 38), (3, 14)],
        &[(20, 2), (31, 36), (2, 14), (38, 14), (9, 36)],
        &[(5, 5), (30, 5), (30, 30), (5, 30), (5, 5), (30, 5), (30, 30), (5, 30)],
        &[(4, 4), (36, 4), (36, 36), (24, 36), (24, 16), (16, 16), (16, 36), (4, 36)],
        &[(-10, 7), (55, 13), (7, 61)],
        &[(1, 1), (38, 2), (2, 3)],
        &[(9, 9), (20, 20)],
    ];
    for context in [even, winding] {
        for shape in shapes {
            let request = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
            talk.send(request);
            let mut request = talk.request(69, 0).u32(first).u32(context).u32(0);
            for &(x, y) in shape {
                request = request.i16(x).i16(y);
            }
            talk.send(request);
            ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
        }
    }
    // 前の点からの座標 (Convex と言った三角形) と、形と座標の読み方の誤り。
    for (shape, mode) in [(2, 1), (3, 0), (0, 2)] {
        let request = talk.request(69, 0).u32(first).u32(even).u8(shape).u8(mode).u16(0).i16(5).i16(5).i16(20).i16(3).i16(-9).i16(25);
        talk.send(request);
        ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
    }
}

#[test]
fn polygons_match_xvfb() {
    compare(Order::Little, polygons);
    compare(Order::Big, polygons);
}

#[test]
fn points_match_xvfb() {
    compare(Order::Little, points);
    compare(Order::Big, points);
}

#[test]
fn thin_segments_match_xvfb() {
    compare(Order::Little, segments);
    compare(Order::Big, segments);
}
