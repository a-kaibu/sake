//! ポインタを動かす要求と、重なりを回す要求、性質の入れ替えの比較。

use super::*;

const WATCHED: u32 = 0x2_0000 | 0x8_0000 | 0x8000 | 0x40 | 0x10 | 0x20 | 0x40_0000;

fn warp(talk: &mut Talk<'_>, (source, destination): (u32, u32), area: (i16, i16, u16, u16), (x, y): (i16, i16)) {
    let request = talk.request(41, 0).u32(source).u32(destination).i16(area.0).i16(area.1).u16(area.2).u16(area.3).i16(x).i16(y);
    talk.send(request);
    let request = talk.request(38, 0).u32(talk.root);
    talk.send(request);
}

/// 画面の上で重なる二つのウィンドウと子の間を、ポインタを動かして回る。
fn warped(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 10, 10, 100, 80, 2, WATCHED));
    create(talk, (2, 0, 60, 40, 100, 80, 0, WATCHED));
    create(talk, (3, 1, 5, 5, 30, 20, 1, WATCHED));
    create(talk, (4, 0, 200, 10, 40, 40, 0, WATCHED));
    for number in [1, 3, 2] {
        on(talk, 8, number);
    }
    let [one, two, three, four] = [1, 2, 3, 4].map(|number| talk.id(number));
    let whole = (0, 0, 0, 0);
    warp(talk, (0, one), whole, (20, 10));
    for (destination, to) in [(three, (2, 2)), (two, (10, 10)), (0, (5, -3)), (0, (0, 0)), (one, (100, 70)), (0, (-3000, -3000)), (0, (3000, 3000)), (talk.root, (75, 55))] {
        warp(talk, (0, destination), whole, to);
    }
    // 元のウィンドウの範囲の中と外、覆われた所、出ていないウィンドウ。ポインタは 2 と 1 の重なる所。
    for (source, area) in [(two, whole), (one, whole), (two, (15, 15, 0, 0)), (two, (16, 0, 0, 0)), (two, (0, 0, 15, 15)), (two, (0, 0, 14, 0)), (four, whole), (three, whole)] {
        warp(talk, (source, talk.root), area, (75, 55));
        warp(talk, (source, 0), area, (1, 0));
        warp(talk, (0, talk.root), whole, (75, 55));
    }
    for (source, destination) in [(9, one), (one, 9), (9, 9)] {
        warp(talk, (source, destination), whole, (0, 0));
    }
}

#[test]
fn warping_the_pointer_matches_xvfb() {
    compare(Order::Little, warped);
    compare(Order::Big, warped);
}

/// 重なる子を持つウィンドウで、下の子を上げ、上の子を下げる。
fn circulated(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 0, 0, 200, 200, 0, WATCHED));
    for (number, x) in [(2, 10), (3, 30), (4, 50), (5, 150)] {
        create(talk, (number, 1, x, x, 40, 40, 1, WATCHED));
    }
    for number in [1, 2, 3, 4, 5] {
        on(talk, 8, number);
    }
    let parent = talk.id(1);
    for direction in [0, 0, 0, 1, 1, 1, 2] {
        let request = talk.request(13, direction).u32(parent);
        talk.send(request);
        on(talk, 15, 1);
    }
    // 重ならない子だけのウィンドウと、無いウィンドウ。
    on(talk, 10, 2);
    on(talk, 10, 3);
    for (direction, window) in [(0, parent), (1, parent), (0, 9)] {
        let request = talk.request(13, direction).u32(window);
        talk.send(request);
        on(talk, 15, 1);
    }
}

#[test]
fn circulating_windows_matches_xvfb() {
    compare(Order::Little, circulated);
    compare(Order::Big, circulated);
}

/// 性質の値を名前の間で回して、一覧と値を読む。
fn rotated(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 0, 0, 10, 10, 0, 0x40_0000));
    let window = talk.id(1);
    for (name, value) in [(39_u32, b"a"), (37, b"b"), (40, b"c"), (36, b"d")] {
        let request = talk.request(18, 0).u32(window).u32(name).u32(31).u32(8).u32(1).padded(value);
        talk.send(request);
    }
    let lists: [(&[u32], i16); 10] = [(&[39, 37, 40], 1), (&[39, 37, 40], -1), (&[39, 37, 40], 5), (&[39, 37], 0), (&[39, 37], 2), (&[], 3), (&[39, 39], 1), (&[39, 38], 1), (&[39, 0], 1), (&[40], 7)];
    for (names, delta) in lists {
        let count = u16::try_from(names.len()).unwrap();
        let request = names.iter().fold(talk.request(114, 0).u32(window).u16(count).i16(delta), |request, &name| request.u32(name));
        talk.send(request);
        on(talk, 21, 1);
        for name in [39_u32, 37, 40, 36] {
            let request = talk.request(20, 0).u32(window).u32(name).u32(0).u32(0).u32(1);
            talk.send(request);
        }
    }
}

#[test]
fn rotating_properties_matches_xvfb() {
    compare(Order::Little, rotated);
    compare(Order::Big, rotated);
}
