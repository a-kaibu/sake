//! 色の表の欄と、画面に入る表の要求を本物と比べる。

use super::*;
use super::script::{on, opened};

const COLORMAP_CHANGE: u32 = 1 << 23;

/// 番号だけを持つ要求。
fn named(talk: &mut Talk<'_>, opcode: u8, id: u32) {
    let request = talk.request(opcode, 0).u32(id);
    talk.send(request);
}

fn freed(talk: &mut Talk<'_>, colormap: u32, mask: u32, pixels: &[u32]) {
    let mut request = talk.request(88, 0).u32(colormap).u32(mask);
    for &pixel in pixels {
        request = request.u32(pixel);
    }
    talk.send(request);
}

fn allocated(talk: &mut Talk<'_>, colormap: u32, [red, green, blue]: [u16; 3]) {
    let request = talk.request(84, 0).u32(colormap).u16(red).u16(green).u16(blue).u16(0);
    talk.send(request);
}

/// 台本の一手。
enum Step {
    Alloc([u16; 3]),
    Free(u32, &'static [u32]),
}

use Step::{Alloc, Free};

const STEPS: &[Step] = &[
    Free(0, &[]),
    Free(0, &[0x0011_2233]),
    Alloc([0x1100, 0x2200, 0x3300]),
    Free(0, &[0x0011_2233]),
    Free(0, &[0x0011_2233]),
    // 二度確保すれば二度放せる。色ごとの欄は画素を越えて数える。
    Alloc([0x1100, 0x2200, 0x3300]),
    Alloc([0x1100, 0x4400, 0x5500]),
    Free(0, &[0x0011_4433, 0x0011_2255]),
    Free(0, &[0x0011_2233]),
    // 色の面のマスク。
    Alloc([0x0100, 0x0200, 0x0300]),
    Alloc([0x0100, 0x0200, 0x0200]),
    Free(1, &[0x0001_0202]),
    Free(0x0100_0000, &[0x0001_0203, 7]),
    Free(0x8000_0000, &[]),
    Free(0, &[0x0100_0000]),
    Free(0x0101_0101, &[0x4000_0000]),
];

fn freeing(talk: &mut Talk<'_>) {
    let colormap = talk.colormap;
    for step in STEPS {
        match *step {
            Alloc(colour) => allocated(talk, colormap, colour),
            Free(mask, pixels) => freed(talk, colormap, mask, pixels),
        }
    }
    freed(talk, 0x200, 0, &[0]);
    // 名前で確保した色も放せる。
    let request = talk.request(85, 0).u32(colormap).u16(3).u16(0).padded(b"red");
    talk.send(request);
    for _ in 0..2 {
        freed(talk, colormap, 0, &[0x00FF_0000]);
    }
}

#[test]
fn freeing_colours_matches_xvfb() {
    compare(Order::Little, freeing);
    compare(Order::Big, freeing);
}

fn writing(talk: &mut Talk<'_>) {
    let colormap = talk.colormap;
    for target in [colormap, 0x200] {
        // StoreColors: 欄一つと、半端な長さ。
        let request = talk.request(89, 0).u32(target).u32(1).u16(2).u16(3).u16(4).u16(7);
        talk.send(request);
        let request = talk.request(89, 0).u32(target).u32(1);
        talk.send(request);
        let request = talk.request(89, 0).u32(target);
        talk.send(request);
        for name in [&b"red"[..], b"no such colour"] {
            let length = u16::try_from(name.len()).unwrap_or_default();
            let request = talk.request(90, 7).u32(target).u32(1).u16(length).u16(0).padded(name);
            talk.send(request);
        }
        for (contiguous, colors) in [(0, 1), (1, 3), (2, 1), (0, 0), (2, 0)] {
            let request = talk.request(86, contiguous).u32(target).u16(colors).u16(1);
            talk.send(request);
            let request = talk.request(87, contiguous).u32(target).u16(colors).u16(1).u16(1).u16(1);
            talk.send(request);
        }
    }
}

#[test]
fn writing_colour_cells_matches_xvfb() {
    compare(Order::Little, writing);
    compare(Order::Big, writing);
}

fn installing(talk: &mut Talk<'_>) {
    let (root, default) = (talk.root, talk.colormap);
    opened(talk, &[(1, 0, 0, 0, 20, 20, 0, COLORMAP_CHANGE), (2, 0, 30, 0, 20, 20, 0, COLORMAP_CHANGE), (3, 1, 0, 0, 5, 5, 0, COLORMAP_CHANGE)], &[1]);
    let request = talk.request(2, 0).u32(root).u32(0x800).u32(COLORMAP_CHANGE);
    talk.send(request);
    let map = talk.id(9);
    let request = talk.request(78, 0).u32(map).u32(root).u32(0x21);
    talk.send(request);
    let request = talk.request(2, 0).u32(talk.id(2)).u32(0x2000).u32(map);
    talk.send(request);
    named(talk, 83, root);
    for opcode in [81, 81, 83] {
        named(talk, opcode, if opcode == 83 { root } else { map });
    }
    on(talk, 3, 2);
    // 入っている表に替えると、属性の知らせも入っていると言う。
    let request = talk.request(2, 0).u32(talk.id(3)).u32(0x2000).u32(map);
    talk.send(request);
    named(talk, 82, default);
    named(talk, 82, map);
    named(talk, 82, map);
    named(talk, 83, root);
    named(talk, 81, map);
    named(talk, 79, map);
    named(talk, 83, root);
    for opcode in [81, 82, 83] {
        named(talk, opcode, 0x200);
    }
}

#[test]
fn installed_colormaps_match_xvfb() {
    compare(Order::Little, installing);
    compare(Order::Big, installing);
}

fn copying(talk: &mut Talk<'_>) {
    let (root, default) = (talk.root, talk.colormap);
    let (first, second) = (talk.id(9), talk.id(10));
    allocated(talk, default, [0x1100, 0x2200, 0x3300]);
    let request = talk.request(80, 0).u32(first).u32(default);
    talk.send(request);
    // 確保した欄は新しい表に移る。
    freed(talk, default, 0, &[0x0011_2233]);
    freed(talk, first, 0, &[0x0011_2233]);
    allocated(talk, first, [0x0100, 0x0200, 0x0300]);
    let request = talk.request(80, 0).u32(second).u32(first);
    talk.send(request);
    freed(talk, second, 0, &[0x0001_0203]);
    for (id, source) in [(first, default), (root, default), (talk.id(11), 0x200)] {
        let request = talk.request(80, 0).u32(id).u32(source);
        talk.send(request);
    }
}

#[test]
fn copying_colormaps_matches_xvfb() {
    compare(Order::Little, copying);
    compare(Order::Big, copying);
}
