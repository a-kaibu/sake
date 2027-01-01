//! 状態を聞く小さい要求を本物と比べる。

use super::*;
use super::script::{opened, PRESS, RELEASE};

fn mapping(talk: &mut Talk<'_>, map: &[u8]) {
    let count = u8::try_from(map.len()).unwrap_or_default();
    let request = talk.request(116, count).padded(map);
    talk.send(request);
    talk.sync();
    let request = talk.request(117, 0);
    talk.send(request);
}

fn pointers(talk: &mut Talk<'_>) {
    for opcode in [44, 117] {
        let request = talk.request(opcode, 0);
        talk.send(request);
    }
    mapping(talk, &[3, 2, 1, 4, 5, 6, 7, 8, 9, 10]);
    mapping(talk, &[3, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    mapping(talk, &[0, 0, 12, 4, 5, 6, 7, 8, 9, 10]);
    mapping(talk, &[1, 2, 3]);
    mapping(talk, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
}

#[test]
fn keymap_and_pointer_mapping_match_xvfb() {
    compare(Order::Little, pointers);
    compare(Order::Big, pointers);
}

fn grabbed(talk: &mut Talk<'_>) {
    opened(talk, &[(1, 0, 10, 10, 40, 40, 0, PRESS | RELEASE)], &[1]);
    let window = talk.id(1);
    let change = |talk: &mut Talk<'_>, cursor: u32, time: u32, events: u16| {
        let request = talk.request(30, 0).u32(cursor).u32(time).u16(events).u16(0);
        talk.send(request);
    };
    change(talk, 0, 0, 0);
    let request = talk.request(26, 0).u32(window).u16(0x0C).u8(1).u8(1).u32(0).u32(0).u32(0);
    talk.send(request);
    change(talk, 0, 0, 0x04);
    change(talk, 0, 1, 0);
    change(talk, 0x200, 0, 0);
    change(talk, 0, 0, 1);
    for cursor in [0, 0x200] {
        let request = talk.request(96, 0).u32(cursor).u16(1).u16(2).u16(3).u16(4).u16(5).u16(6);
        talk.send(request);
    }
}

#[test]
fn changing_grabs_and_cursors_matches_xvfb() {
    compare(Order::Little, grabbed);
    compare(Order::Big, grabbed);
}

/// 左右を入れ替えた割り当てで押すと、右のボタンとして届く。
fn swapped(talk: &mut Talk<'_>) {
    opened(talk, &[(1, 0, 10, 10, 40, 40, 0, PRESS | RELEASE)], &[1]);
    mapping(talk, &[3, 2, 1, 4, 5, 6, 7, 8, 9, 10]);
    talk.sync();
    talk.click(20, 20);
    mapping(talk, &[0, 2, 1, 4, 5, 6, 7, 8, 9, 10]);
    talk.sync();
    talk.click(25, 25);
    mapping(talk, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
}

#[test]
fn a_swapped_mapping_clicks_like_xvfb() {
    compare(Order::Little, swapped);
    compare(Order::Big, swapped);
}
