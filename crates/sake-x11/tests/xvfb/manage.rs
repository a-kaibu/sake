//! 色を取って調べる、子をまとめて隠して捨てる、性質の名前の一覧、GC の写しの比較。

use super::*;
use super::pictures::send_and_read;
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
        let request = talk.request(70, 0).u32(picture).u32(into).i16(1).i16(1).u16(9).u16(5);
        send_and_read(talk, request, picture, (16, 8));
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

/// 出ているウィンドウと隠れたウィンドウを移す。移せない組み合わせは誤り。
fn reparented(talk: &mut Talk<'_>) {
    const EVENTS: u32 = 0x2_0000 | 0x8_0000 | 0x8000;
    let request = talk.request(2, 0).u32(talk.root).u32(0x800).u32(0x8_0000);
    talk.send(request);
    create(talk, (1, 0, 10, 10, 100, 80, 2, EVENTS));
    create(talk, (2, 0, 60, 40, 120, 90, 0, EVENTS));
    create(talk, (3, 1, 5, 5, 40, 30, 1, EVENTS));
    create(talk, (4, 3, 2, 2, 10, 10, 0, EVENTS));
    for number in [1, 2, 4, 3] {
        on(talk, 8, number);
    }
    // 別の親、同じ親、根へ。
    for (window, parent) in [(3, 2), (3, 2), (3, 0)] {
        reparent(talk, (window, parent), (7, -3));
        tree(talk);
    }
    // 隠れているウィンドウは出さない。
    on(talk, 10, 3);
    reparent(talk, (3, 1), (20, 20));
    tree(talk);
    // `InputOnly` の親には描けるウィンドウを置けない。`InputOnly` は置ける。
    for number in [5, 6] {
        let request = talk.request(1, 0).u32(talk.id(number)).u32(talk.root).i16(0).i16(0).u16(9).u16(9).u16(0).u16(2).u32(0).u32(0);
        talk.send(request);
    }
    reparent(talk, (2, 5), (0, 0));
    reparent(talk, (6, 5), (1, 1));
    // 自分と子孫、根、無いウィンドウ。
    for (window, parent) in [(1, 1), (1, 4), (9, 1), (1, 9)] {
        reparent(talk, (window, parent), (0, 0));
    }
    let request = talk.request(7, 0).u32(talk.root).u32(talk.id(1)).i16(0).i16(0);
    talk.send(request);
    let request = talk.request(7, 0).u32(talk.id(1)).u32(talk.root);
    talk.send(request);
    tree(talk);
}

/// `window` を `parent` (0 は根) の中の位置に移す。
fn reparent(talk: &mut Talk<'_>, (window, parent): (u32, u32), (x, y): (i16, i16)) {
    let parent = if parent == 0 { talk.root } else { talk.id(parent) };
    let request = talk.request(7, 0).u32(talk.id(window)).u32(parent).i16(x).i16(y);
    talk.send(request);
}

/// 二つのウィンドウの子の並び。
fn tree(talk: &mut Talk<'_>) {
    for number in [1, 2] {
        on(talk, 15, number);
    }
}

#[test]
fn reparenting_matches_xvfb() {
    compare(Order::Little, reparented);
    compare(Order::Big, reparented);
}

/// 色の名前を調べる。全部の名前と、大文字と小文字の違い、無い名前、無い表。
fn names(talk: &mut Talk<'_>) {
    let table = include_str!("../../src/server/rgb.txt");
    let known = table.lines().filter(|line| !line.starts_with('!')).filter_map(|line| line.splitn(4, ' ').nth(3));
    let others = ["RED", "Dark Slate Gray", "no such colour", "", "red ", " red", "#ff0000", "grey100", "gray101"];
    for name in known.chain(others) {
        named(talk, talk.colormap, name);
    }
    named(talk, 5, "red");
}

fn named(talk: &mut Talk<'_>, colormap: u32, name: &str) {
    let length = u16::try_from(name.len()).unwrap();
    for opcode in [85, 92] {
        let request = talk.request(opcode, 0).u32(colormap).u16(length).u16(0).padded(name.as_bytes());
        talk.send(request);
    }
}

#[test]
fn colour_names_match_xvfb() {
    compare(Order::Little, names);
    compare(Order::Big, names);
}
