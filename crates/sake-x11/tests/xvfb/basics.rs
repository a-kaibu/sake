//! アトム・誤り・ウィンドウ・性質の比較。

use super::*;

pub(super) fn atoms(talk: &mut Talk<'_>) {
    for atom in [0, 1, 4, 31, 39, 67, 68, 0x1234_5678] {
        let request = talk.request(17, 0).u32(atom);
        talk.send(request);
    }
    for atom in 1..=68 {
        let request = talk.request(17, 0).u32(atom);
        talk.send(request);
    }
    for (only, name) in [(0, "WM_NAME"), (1, "SAKE_MISSING"), (0, "SAKE_NEW"), (1, "SAKE_NEW"), (2, "X")] {
        let request = talk.request(16, only).u16(u16::try_from(name.len()).unwrap()).u16(0).padded(name.as_bytes());
        talk.send(request);
    }
}

pub(super) fn errors(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
    create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
    create(talk, (2, 9, 0, 0, 10, 10, 0, 0));
    create(talk, (2, 0, 0, 0, 0, 10, 0, 0));
    create(talk, (2, 0, 0, 0, 10, 10, 0, 0xFF00_0000));
    for opcode in [4, 8, 10, 14, 15] {
        on(talk, opcode, 9);
    }
    let request = talk.request(8, 0).u32(1).u32(2);
    talk.send(request);
    let request = talk.request(120, 0);
    talk.send(request);
    let request = talk.request(55, 0).u32(talk.id(3)).u32(talk.id(1)).u32(1 << 30);
    talk.send(request);
    let request = talk.request(60, 0).u32(talk.id(3));
    talk.send(request);
    let request = talk.request(45, 0).u32(talk.id(4)).u16(9).u16(0).padded(b"no-such-f");
    talk.send(request);
    let request = talk.request(46, 0).u32(talk.id(4));
    talk.send(request);
    let request = talk.request(127, 0).u32(0).u32(0);
    talk.send(request);
}

pub(super) fn windows(talk: &mut Talk<'_>) {
    let request = talk.request(2, 0).u32(talk.root).u32(0x800).u32(SUBSTRUCTURE);
    talk.send(request);
    create(talk, (1, 0, 10, 20, 200, 100, 2, EXPOSURE | STRUCTURE | SUBSTRUCTURE));
    create(talk, (2, 1, 5, 5, 40, 30, 1, EXPOSURE | STRUCTURE));
    create(talk, (3, 1, 30, 20, 50, 40, 0, EXPOSURE));
    create(talk, (4, 0, 150, 60, 100, 100, 0, EXPOSURE));
    on(talk, 8, 2);
    on(talk, 8, 3);
    on(talk, 8, 1);
    on(talk, 8, 1);
    on(talk, 8, 4);
    talk.sync();
    on(talk, 10, 3);
    on(talk, 10, 4);
    on(talk, 8, 3);
    on(talk, 8, 4);
    talk.sync();
    for number in [1, 2, 3] {
        on(talk, 14, number);
        on(talk, 15, number);
    }
    // ClearArea の Expose は、見えている所だけ。
    let request = talk.request(61, 1).u32(talk.id(1)).i16(0).i16(0).u16(0).u16(0);
    talk.send(request);
    on(talk, 4, 3);
    on(talk, 4, 1);
}

pub(super) fn change(talk: &mut Talk<'_>, mode: u8, (kind, bits): (u32, u8), data: &[u32]) {
    let header = talk.request(18, mode).u32(talk.id(1)).u32(39).u32(kind).u8(bits).u8(0).u16(0).u32(u32::try_from(data.len()).unwrap());
    let request = data.iter().fold(header, |request, value| match bits {
        8 => request.u8(u8::try_from(*value).unwrap()),
        16 => request.u16(u16::try_from(*value).unwrap()),
        _ => request.u32(*value),
    });
    talk.send(request);
}

pub(super) fn get(talk: &mut Talk<'_>, delete: u8, kind: u32, (offset, length): (u32, u32)) {
    let request = talk.request(20, delete).u32(talk.id(1)).u32(39).u32(kind).u32(offset).u32(length);
    talk.send(request);
}

pub(super) fn properties(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 0, 0, 10, 10, 0, PROPERTY));
    get(talk, 0, 0, (0, 10));
    let letters: Vec<u32> = b"hello, world".iter().copied().map(u32::from).collect();
    change(talk, 0, (31, 8), &letters);
    change(talk, 2, (31, 8), &letters[..3]);
    change(talk, 1, (31, 8), &letters[..2]);
    change(talk, 2, (31, 16), &[1]);
    change(talk, 3, (31, 8), &[1]);
    change(talk, 0, (31, 9), &[1]);
    get(talk, 0, 0, (0, 100));
    get(talk, 0, 31, (1, 2));
    get(talk, 1, 6, (0, 100));
    get(talk, 0, 31, (100, 1));
    get(talk, 1, 31, (0, 100));
    get(talk, 0, 31, (0, 100));
    for bits in [16, 32] {
        change(talk, 0, (6, bits), &[1, 0x1234, 7]);
        get(talk, 0, 6, (0, 100));
    }
    for _ in 0..2 {
        let request = talk.request(19, 0).u32(talk.id(1)).u32(39);
        talk.send(request);
    }
}

pub(super) fn clicks(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 100, 100, 200, 120, 3, PRESS));
    create(talk, (2, 1, 10, 10, 60, 20, 1, PRESS | RELEASE));
    create(talk, (3, 1, 100, 10, 60, 20, 0, 0));
    for number in [2, 3, 1] {
        on(talk, 8, number);
    }
    talk.sync();
    talk.click(120, 122);
    // 押下を選ばない子の上は、親が受ける。
    talk.click(220, 120);
    talk.click(105, 200);
    talk.click(900, 700);
}

#[test]
fn atoms_match_xvfb() {
    compare(Order::Little, atoms);
    compare(Order::Big, atoms);
}

#[test]
fn errors_match_xvfb() {
    compare(Order::Little, errors);
}

#[test]
fn windows_and_exposures_match_xvfb() {
    compare(Order::Little, windows);
    compare(Order::Big, windows);
}

#[test]
fn properties_match_xvfb() {
    compare(Order::Little, properties);
    compare(Order::Big, properties);
}

#[test]
fn button_events_match_xvfb() {
    compare(Order::Little, clicks);
}

/// 色の表を作り、ウィンドウに付けて、属性と知らせを見て、捨てる。
fn colormaps(talk: &mut Talk<'_>) {
    let root = talk.root;
    // ColormapChange を選んだ親と子。
    create(talk, (1, 0, 0, 0, 20, 20, 0, 1 << 23));
    create(talk, (2, 1, 0, 0, 10, 10, 0, 1 << 23));
    let [window, child, map, other] = [1, 2, 3, 4].map(|number| talk.id(number));
    // 見た目の番号は、接続の返事の根の窓の属性と同じもの。
    on(talk, 3, 1);
    let visual = 0x21;
    let make = |talk: &mut Talk<'_>, alloc: u8, id: u32, window: u32, visual: u32| {
        let request = talk.request(78, alloc).u32(id).u32(window).u32(visual);
        talk.send(request);
    };
    make(talk, 0, map, root, visual);
    // 誤り: 使っている番号、無いウィンドウ、違う見た目、全部の確保、知らない確保の仕方。
    make(talk, 0, map, root, visual);
    make(talk, 0, other, talk.id(9), visual);
    make(talk, 0, other, root, 5);
    make(talk, 1, other, root, visual);
    make(talk, 2, other, root, visual);
    let set = |talk: &mut Talk<'_>, window: u32, colormap: u32| {
        let request = talk.request(2, 0).u32(window).u32(1 << 13).u32(colormap);
        talk.send(request);
    };
    set(talk, window, map);
    set(talk, window, map);
    on(talk, 3, 1);
    // 親から写す。根には写す元が無い。無い表。
    set(talk, child, 0);
    on(talk, 3, 2);
    set(talk, root, 0);
    set(talk, child, other);
    let request = talk.request(79, 0).u32(map);
    talk.send(request);
    on(talk, 3, 1);
    on(talk, 3, 2);
    // 表の無い親からは写せない。
    set(talk, child, 0);
    let request = talk.request(1, 0).u32(talk.id(5)).u32(window).i16(0).i16(0).u16(5).u16(5).u16(0).u16(0).u32(0).u32(0);
    talk.send(request);
    let request = talk.request(79, 0).u32(map);
    talk.send(request);
    // 親と違う表を持つ子には知らせる。始めの表を捨てる要求は何もしない。
    make(talk, 0, other, root, visual);
    set(talk, window, 0);
    set(talk, child, other);
    let request = talk.request(79, 0).u32(other);
    talk.send(request);
    on(talk, 3, 2);
    let request = talk.request(79, 0).u32(0x20);
    talk.send(request);
    on(talk, 3, 1);
}

#[test]
fn colormaps_match_xvfb() {
    compare(Order::Little, colormaps);
    compare(Order::Big, colormaps);
}

/// BIG-REQUESTS を聞いて有効にし、長い形の要求を送る。
fn long_requests(talk: &mut Talk<'_>) {
    for name in [&b"BIG-REQUESTS"[..], b"BIG-REQUEST", b"NOT-THERE"] {
        let request = talk.request(98, 0).u16(u16::try_from(name.len()).unwrap()).u16(0).padded(name);
        talk.send(request);
    }
    let request = talk.request(133, 0);
    talk.send(request);
    create(talk, (1, 0, 0, 0, 20, 20, 0, 0));
    let request = talk.request(3, 0).u32(talk.id(1));
    talk.send_long(request, None);
    // 長い形でなければ送れない大きさ (65536 単位より大きい)。
    let root = talk.root;
    pixmap(talk, 2, 24, root, (300, 300));
    let request = talk.request(55, 0).u32(talk.id(3)).u32(talk.id(2)).u32(0);
    talk.send(request);
    let pixels = [0x11_u8, 0x22, 0x33, 0].repeat(90_000);
    let request = talk.request(72, 2).u32(talk.id(2)).u32(talk.id(3)).u16(300).u16(300).i16(0).i16(0).u8(0).u8(24).u16(0).padded(&pixels);
    let units = u32::try_from(request.bytes.len() / 4).unwrap().wrapping_add(1);
    talk.send_long(request, Some(units));
    crate::compared::pictures::ask_image(talk, talk.id(2), (297, 297), (3, 3), u32::MAX);
}

#[test]
fn long_requests_match_xvfb() {
    compare(Order::Little, long_requests);
    compare(Order::Big, long_requests);
}
