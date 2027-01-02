//! `CopyPlane` を本物と比べる。

use super::*;
use super::pictures::{ask_image, canvas};
use super::script::{opened, EXPOSURE};

/// (写し元、写し先、GC) と (写し元の位置、写し先の位置、大きさ、面)。
fn plane(talk: &mut Talk<'_>, [source, target, context]: [u32; 3], [from, to, size]: [(i16, i16); 3], bit: u32) {
    let request = talk.request(63, 0).u32(source).u32(target).u32(context).i16(from.0).i16(from.1).i16(to.0).i16(to.1).i16(size.0).i16(size.1).u32(bit);
    talk.send(request);
}

const PLACES: [[(i16, i16); 3]; 4] = [[(0, 0), (0, 0), (20, 20)], [(3, 2), (10, 11), (20, 20)], [(-4, -4), (2, 2), (12, 12)], [(30, 30), (1, 1), (20, 20)]];

fn copies(talk: &mut Talk<'_>) {
    let (deep, [blank, paint, xor]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1], [6, 0x0000_FF00, 1]]);
    for (context, (bit, value)) in [(paint, (3, 0x0000_1122)), (xor, (0, 6))] {
        let request = talk.request(56, 0).u32(context).u32(1 << bit).u32(value);
        talk.send(request);
    }
    // 写し元の模様。
    let clear = talk.request(70, 0).u32(deep).u32(blank).i16(0).i16(0).u16(40).u16(40);
    talk.send(clear);
    let spot = talk.request(70, 0).u32(deep).u32(paint).i16(2).i16(3).u16(9).u16(7).i16(15).i16(1).u16(4).u16(12);
    talk.send(spot);
    let other = talk.id(20);
    let request = talk.request(53, 24).u32(other).u32(deep).u16(40).u16(40);
    talk.send(request);
    for context in [paint, xor] {
        for place in PLACES {
            let clear = talk.request(70, 0).u32(other).u32(blank).i16(0).i16(0).u16(40).u16(40);
            talk.send(clear);
            for bit in [1, 0x100, 0x80_0000] {
                plane(talk, [deep, other, context], place, bit);
                ask_image(talk, other, (0, 0), (40, 40), u32::MAX);
            }
        }
    }
    for bit in [0, 3, 0x0100_0000] {
        plane(talk, [deep, other, paint], PLACES[0], bit);
    }
    plane(talk, [0x200, other, paint], PLACES[0], 1);
    plane(talk, [deep, 0x200, paint], PLACES[0], 1);
    // ウィンドウへ写すと、写し元の無い所を知らせる。
    opened(talk, &[(1, 0, 5, 5, 40, 40, 0, EXPOSURE)], &[1]);
    let window = talk.id(1);
    let request = talk.request(55, 0).u32(talk.id(30)).u32(window).u32(4).u32(0x00AB_CDEF);
    talk.send(request);
    let context = talk.id(30);
    for place in PLACES {
        plane(talk, [deep, window, context], place, 1);
    }
}

#[test]
fn copying_a_plane_matches_xvfb() {
    compare(Order::Little, copies);
    compare(Order::Big, copies);
}

/// 深さ 1 の写し元の面は 1 だけ。
fn shallow(talk: &mut Talk<'_>) {
    let (deep, [_, paint, _]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1], [6, 0x0000_FF00, 1]]);
    let (bitmap, context) = (talk.id(20), talk.id(21));
    let request = talk.request(53, 1).u32(bitmap).u32(deep).u16(16).u16(16);
    talk.send(request);
    let request = talk.request(55, 0).u32(context).u32(bitmap).u32(4).u32(1);
    talk.send(request);
    let fill = talk.request(70, 0).u32(bitmap).u32(context).i16(1).i16(2).u16(5).u16(6);
    talk.send(fill);
    for bit in [1, 2] {
        plane(talk, [bitmap, deep, paint], [(0, 0), (4, 4), (16, 16)], bit);
    }
    ask_image(talk, deep, (0, 0), (24, 24), u32::MAX);
}

#[test]
fn copying_from_a_bitmap_matches_xvfb() {
    compare(Order::Little, shallow);
    compare(Order::Big, shallow);
}
