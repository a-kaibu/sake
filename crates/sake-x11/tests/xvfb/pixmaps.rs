//! pixmap・切り抜き・子をまとめて見せる要求の比較。

use super::*;

pub(super) fn pixmap(talk: &mut Talk<'_>, number: u32, depth: u8, drawable: u32, (width, height): (u16, u16)) {
    let request = talk.request(53, depth).u32(talk.id(number)).u32(drawable).u16(width).u16(height);
    talk.send(request);
}

pub(super) fn image(talk: &mut Talk<'_>, format: u8, (drawable, context): (u32, u32), (left_pad, depth): (u8, u8), length: usize) {
    let request = talk.request(72, format).u32(talk.id(drawable)).u32(talk.id(context)).u16(5).u16(3).i16(0).i16(0).u8(left_pad).u8(depth).u16(0);
    let request = request.padded(&vec![0; length]);
    talk.send(request);
}

pub(super) fn pixmaps(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 0, 0, 10, 10, 0, 0));
    let window = talk.id(1);
    let missing = talk.id(9);
    // 同じ番号の二度目、無い深さ、幅 0、無い drawable を含む。
    for (number, depth, drawable, size) in [(2, 24, window, (5, 3)), (3, 1, window, (5, 3)), (2, 24, window, (5, 3)), (4, 3, window, (5, 3)), (4, 24, window, (0, 3)), (4, 24, missing, (5, 3))] {
        pixmap(talk, number, depth, drawable, size);
    }
    for number in [2, 3, 9] {
        on(talk, 14, number);
    }
    for (context, drawable) in [(5, 2), (6, 3)] {
        let request = talk.request(55, 0).u32(talk.id(context)).u32(talk.id(drawable)).u32(0);
        talk.send(request);
    }
    // tile は GC と同じ深さ、stipple は深さ 1。
    for (context, bit, value) in [(5, 10, 2), (5, 10, 3), (5, 11, 3), (5, 11, 2), (5, 10, 9), (6, 10, 3)] {
        let request = talk.request(56, 0).u32(talk.id(context)).u32(1 << bit).u32(talk.id(value));
        talk.send(request);
    }
    // (形式, (drawable, GC), (左の詰め, 深さ), 長さ)
    for (format, on, shape, length) in [
        (2, (2, 5), (0, 24), 60),
        (2, (2, 5), (0, 24), 56),
        (2, (2, 5), (1, 24), 60),
        (2, (2, 5), (0, 1), 12),
        (2, (3, 6), (0, 1), 12),
        (0, (2, 5), (0, 1), 12),
        (0, (2, 5), (30, 1), 24),
        (0, (3, 6), (0, 24), 12),
        (3, (2, 5), (0, 24), 60),
        (2, (2, 6), (0, 24), 60),
    ] {
        image(talk, format, on, shape, length);
    }
    // 背景の pixmap は窓と同じ深さ。
    for (number, value) in [(7, 2), (8, 3), (8, 9)] {
        let request = talk.request(1, 0).u32(talk.id(number)).u32(talk.root).i16(0).i16(0).u16(5).u16(5).u16(0).u16(0).u32(0).u32(1).u32(talk.id(value));
        talk.send(request);
    }
    for number in [2, 2, 3] {
        on(talk, 54, number);
    }
}

pub(super) fn clip(talk: &mut Talk<'_>, ordering: u8, context: u32, rects: &[i16]) {
    let request = talk.request(59, ordering).u32(talk.id(context)).i16(1).i16(2);
    let request = rects.iter().fold(request, |request, &value| request.i16(value));
    talk.send(request);
}

pub(super) fn clips(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 0, 0, 100, 100, 0, 0));
    let request = talk.request(55, 0).u32(talk.id(2)).u32(talk.id(1)).u32(0);
    talk.send(request);
    for ordering in 0..5 {
        clip(talk, ordering, 2, &[0, 0, 10, 10, 20, 0, 10, 10, 0, 20, 10, 10]);
        clip(talk, ordering, 2, &[0, 20, 10, 10, 0, 0, 10, 10]);
        clip(talk, ordering, 2, &[20, 0, 10, 10, 0, 0, 10, 10]);
        clip(talk, ordering, 2, &[0, 0, 10, 10, 0, 5, 10, 10]);
    }
    clip(talk, 0, 2, &[]);
    clip(talk, 0, 2, &[1, 2, 3]);
    clip(talk, 0, 2, &[1, 2]);
    clip(talk, 0, 9, &[]);
}

/// 子をまとめて見せる時の知らせと `Expose` の順。
pub(super) fn subwindows(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 10, 10, 200, 100, 0, EXPOSURE | SUBSTRUCTURE));
    create(talk, (2, 1, 5, 5, 60, 40, 1, EXPOSURE | STRUCTURE));
    create(talk, (3, 1, 30, 20, 60, 40, 1, EXPOSURE | STRUCTURE));
    create(talk, (4, 1, 100, 20, 60, 40, 1, EXPOSURE));
    create(talk, (5, 2, 2, 2, 20, 20, 0, EXPOSURE));
    on(talk, 8, 3);
    on(talk, 9, 1);
    talk.sync();
    on(talk, 9, 2);
    on(talk, 8, 1);
    talk.sync();
    on(talk, 9, 1);
    for number in [2, 3, 4] {
        on(talk, 10, number);
    }
    talk.sync();
    on(talk, 9, 1);
    on(talk, 9, 9);
}

#[test]
fn pixmaps_match_xvfb() {
    compare(Order::Little, pixmaps);
    compare(Order::Big, pixmaps);
}

#[test]
fn clip_rectangles_match_xvfb() {
    compare(Order::Little, clips);
    compare(Order::Big, clips);
}

#[test]
fn mapping_all_children_matches_xvfb() {
    compare(Order::Little, subwindows);
    compare(Order::Big, subwindows);
}
