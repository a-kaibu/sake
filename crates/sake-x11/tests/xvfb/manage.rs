//! 色を取って調べる、子をまとめて隠して捨てる、性質の名前の一覧、GC の写しの比較。

use super::*;
use super::pictures::ask_image;
use super::pixmaps::pixmap;

/// 既定の色の表で色を取り、画素の色を調べる。無い表と、色の面の外の画素は誤り。
fn colours(talk: &mut Talk<'_>) {
    let colormap = talk.colormap;
    for (red, green, blue) in [(0_u16, 0_u16, 0_u16), (0xFFFF, 0x8000, 0x1234), (0x00FF, 0x0100, 0xFF00)] {
        let request = talk.request(84, 0).u32(colormap).u16(red).u16(green).u16(blue).u16(0);
        talk.send(request);
    }
    let pixels: [&[u32]; 4] = [&[], &[0, 0x0012_3456, 0x00FF_FFFF], &[1, 0x0100_0000], &[0xFFFF_FFFF]];
    for pixels in pixels {
        let request = pixels.iter().fold(talk.request(91, 0).u32(colormap), |request, &pixel| request.u32(pixel));
        talk.send(request);
    }
    for opcode in [84, 91] {
        let request = talk.request(opcode, 0).u32(5).u32(0).u32(0);
        talk.send(request);
    }
}

#[test]
fn colours_match_xvfb() {
    compare(Order::Little, colours);
    compare(Order::Big, colours);
}

/// 重なる子を持つウィンドウで、子を全部隠し、出し直して、全部捨てる。性質は足して、置き換えて、消して、一覧にする。
fn managed(talk: &mut Talk<'_>) {
    const STRUCTURE: u32 = 0x2_0000 | 0x8_0000 | 0x8000;
    create(talk, (1, 0, 10, 10, 100, 80, 0, STRUCTURE));
    for (number, x) in [(2, 5), (3, 20), (4, 60)] {
        create(talk, (number, 1, x, x, 30, 30, 1, STRUCTURE));
    }
    on(talk, 8, 1);
    on(talk, 9, 1);
    on(talk, 11, 1);
    on(talk, 11, 1);
    on(talk, 9, 1);
    let window = talk.id(1);
    for name in [39_u32, 37, 40] {
        let request = talk.request(18, 0).u32(window).u32(name).u32(31).u32(8).u32(1).padded(b"a");
        talk.send(request);
    }
    on(talk, 21, 1);
    let request = talk.request(18, 0).u32(window).u32(39).u32(31).u32(8).u32(1).padded(b"b");
    talk.send(request);
    on(talk, 21, 1);
    let request = talk.request(19, 0).u32(window).u32(37);
    talk.send(request);
    on(talk, 21, 1);
    on(talk, 5, 1);
    on(talk, 15, 1);
    for opcode in [5, 11, 21] {
        on(talk, opcode, 9);
    }
}

#[test]
fn subwindows_and_property_names_match_xvfb() {
    compare(Order::Little, managed);
    compare(Order::Big, managed);
}

/// `context` で長方形を塗って、pixmap の全体を読み戻す。
fn drawn(talk: &mut Talk<'_>, picture: u32, context: u32) {
    let request = talk.request(70, 0).u32(picture).u32(context).i16(1).i16(1).u16(9).u16(5);
    talk.send(request);
    ask_image(talk, picture, (0, 0), (16, 8), u32::MAX);
}

/// 既定の値の GC を作る。
fn context(talk: &mut Talk<'_>, context: u32, drawable: u32) {
    let request = talk.request(55, 0).u32(context).u32(drawable).u32(0);
    talk.send(request);
}

fn copy_context(talk: &mut Talk<'_>, (source, destination): (u32, u32), chosen: u32) {
    let request = talk.request(57, 0).u32(source).u32(destination).u32(chosen);
    talk.send(request);
}

/// GC の属性を写して描く。深さの違う GC と、無い旗は誤り。
fn copied_context(talk: &mut Talk<'_>) {
    let root = talk.root;
    pixmap(talk, 1, 24, root, (16, 8));
    pixmap(talk, 2, 1, root, (16, 8));
    let [picture, bits, from, into, shallow] = [1, 2, 3, 4, 5].map(|number| talk.id(number));
    context(talk, from, picture);
    context(talk, into, picture);
    context(talk, shallow, bits);
    // function (xor) と前景。
    let request = talk.request(56, 0).u32(from).u32(0x5).u32(6).u32(0x0012_3456);
    talk.send(request);
    for chosen in [0x4_u32, 0x1, 0x7F_FFFF] {
        copy_context(talk, (from, into), chosen);
        drawn(talk, picture, into);
    }
    for (source, destination, chosen) in [(from, shallow, 4), (from, into, 0x80_0000), (from, 5, 4), (5, into, 4)] {
        copy_context(talk, (source, destination), chosen);
    }
}

#[test]
fn copied_contexts_match_xvfb() {
    compare(Order::Little, copied_context);
    compare(Order::Big, copied_context);
}
