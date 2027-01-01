//! ポインタとキーボードの掴み、掴みの間の出入りと焦点の知らせ、入力の届け先。

use super::*;
use super::events::ENTER_LEAVE;

const FOCUS: u32 = 1 << 21;
const WATCHED: u32 = ENTER_LEAVE | FOCUS;

/// 入力は別の接続から届くので、掴みの要求が済むのを待ってから起こす。
fn click(talk: &mut Talk<'_>, x: i16, y: i16) {
    talk.sync();
    talk.click(x, y);
}

fn typed(talk: &mut Talk<'_>, text: &str) {
    talk.sync();
    talk.type_text(text);
}

/// 画面の中央のポインタは、1 の子の 2 の上。3 は離れた所の窓で、4 はその子、5 は見せていない窓。
fn windows(talk: &mut Talk<'_>) {
    let request = talk.request(2, 0).u32(talk.root).u32(0x800).u32(WATCHED);
    talk.send(request);
    create(talk, (1, 0, 480, 350, 100, 80, 0, WATCHED | PRESS | RELEASE | KEY));
    create(talk, (2, 1, 10, 10, 60, 50, 0, WATCHED));
    create(talk, (3, 0, 10, 10, 80, 80, 0, WATCHED));
    create(talk, (4, 3, 10, 10, 40, 40, 0, WATCHED));
    create(talk, (5, 0, 200, 10, 40, 40, 0, WATCHED));
    for number in [2, 1, 4, 3] {
        on(talk, 8, number);
    }
    talk.sync();
}

fn keyboard(talk: &mut Talk<'_>, (window, owner, time, modes): (u32, u8, u32, [u8; 2])) {
    let request = talk.request(31, owner).u32(window).u32(time).u8(modes[0]).u8(modes[1]).u16(0);
    talk.send(request);
}

fn pointer(talk: &mut Talk<'_>, (window, owner, events, time): (u32, u8, u16, u32)) {
    let request = talk.request(26, owner).u32(window).u16(events).u8(1).u8(1).u32(0).u32(0).u32(time);
    talk.send(request);
}

fn release(talk: &mut Talk<'_>, opcode: u8, time: u32) {
    let request = talk.request(opcode, 0).u32(time);
    talk.send(request);
}

/// キーボードの掴みを窓から窓へ移して、焦点の知らせを聞く。
pub(super) fn focus(talk: &mut Talk<'_>) {
    windows(talk);
    let [one, two, three, four] = [1, 2, 3, 4].map(|number| talk.id(number));
    let root = talk.root;
    for first in [one, two, three, four, root] {
        keyboard(talk, (first, 0, 0, [1, 1]));
        release(talk, 32, 0);
    }
    for window in [one, two, one, three, four, three, root, two, root, four, two, two] {
        keyboard(talk, (window, 0, 0, [1, 1]));
    }
    release(talk, 32, 0);
    release(talk, 32, 0);
}

/// ポインタを掴んで、掴んだ接続に届く出入りと押下を聞く。
pub(super) fn pointers(talk: &mut Talk<'_>) {
    windows(talk);
    let [one, two, three, four] = [1, 2, 3, 4].map(|number| talk.id(number));
    let root = talk.root;
    let presses = u16::try_from(PRESS | RELEASE | ENTER_LEAVE).unwrap();
    for (window, owner, events) in [(three, 0, presses), (three, 1, presses), (three, 0, 0), (two, 0, presses), (two, 1, 4), (root, 1, presses), (four, 0, 48)] {
        pointer(talk, (window, owner, events, 0));
        for (x, y) in [(512, 384), (30, 30), (485, 355), (900, 700), (512, 384)] {
            click(talk, x, y);
        }
        release(talk, 27, 0);
        talk.sync();
    }
    // 掴みを掴み直す。
    pointer(talk, (one, 0, presses, 0));
    pointer(talk, (three, 0, presses, 0));
    pointer(talk, (two, 1, presses, 0));
    release(talk, 27, 0);
}

/// キーボードを掴んで打つ。
pub(super) fn typing(talk: &mut Talk<'_>) {
    windows(talk);
    let [one, two, three] = [1, 2, 3].map(|number| talk.id(number));
    for (window, owner) in [(three, 0), (three, 1), (one, 0), (two, 1), (talk.root, 1)] {
        keyboard(talk, (window, owner, 0, [1, 1]));
        typed(talk, "a");
        release(talk, 32, 0);
        talk.sync();
    }
}

/// 掴みの要求の誤りと状態、掴んだ窓が見えなくなるとき。
pub(super) fn refusals(talk: &mut Talk<'_>) {
    windows(talk);
    let [one, two, three, hidden] = [1, 2, 3, 5].map(|number| talk.id(number));
    keyboard(talk, (one, 2, 0, [1, 1]));
    keyboard(talk, (one, 0, 0, [2, 1]));
    keyboard(talk, (one, 0, 0, [1, 2]));
    keyboard(talk, (one, 2, 0, [3, 2]));
    keyboard(talk, (7, 0, 0, [1, 1]));
    keyboard(talk, (hidden, 0, 0, [1, 1]));
    pointer(talk, (one, 0, 0x8000, 0));
    pointer(talk, (one, 3, 0, 0));
    pointer(talk, (7, 0, 0, 0));
    pointer(talk, (hidden, 0, 0, 0));
    for (confine, cursor) in [(7_u32, 0_u32), (0, 7), (0, one)] {
        let request = talk.request(26, 0).u32(one).u16(0).u8(1).u8(1).u32(confine).u32(cursor).u32(0);
        talk.send(request);
    }
    keyboard(talk, (one, 0, 0, [1, 1]));
    keyboard(talk, (three, 0, 1, [1, 1]));
    pointer(talk, (one, 0, 0, 0));
    pointer(talk, (three, 0, 0, 1));
    release(talk, 32, 1);
    release(talk, 27, 1);
    // 掴みが残っているので、打った文字は掴んだ窓へ届く。
    typed(talk, "b");
    // 掴んだ窓を隠すと、掴みが解ける。
    on(talk, 10, 1);
    talk.sync();
    typed(talk, "c");
    on(talk, 8, 1);
    keyboard(talk, (two, 0, 0, [1, 1]));
    pointer(talk, (two, 0, 48, 0));
    on(talk, 4, 1);
    talk.sync();
}

#[test]
fn keyboard_grabs_move_the_focus_like_xvfb() {
    compare(Order::Little, focus);
    compare(Order::Big, focus);
}

#[test]
fn pointer_grabs_match_xvfb() {
    compare(Order::Little, pointers);
    compare(Order::Big, pointers);
}

#[test]
fn grabbed_typing_matches_xvfb() {
    compare(Order::Little, typing);
    compare(Order::Big, typing);
}

#[test]
fn refused_grabs_match_xvfb() {
    compare(Order::Little, refusals);
    compare(Order::Big, refusals);
}

fn button(talk: &mut Talk<'_>, (window, owner): (u32, u8), (number, modifiers): (u8, u16), events: u16) {
    let request = talk.request(28, owner).u32(window).u16(events).u8(1).u8(1).u32(0).u32(0).u8(number).u8(0).u16(modifiers);
    talk.send(request);
}

fn key(talk: &mut Talk<'_>, (window, owner): (u32, u8), (code, modifiers): (u8, u16)) {
    let request = talk.request(33, owner).u32(window).u16(modifiers).u8(code).u8(1).u8(1).u8(0).u16(0);
    talk.send(request);
}

fn ungrab(talk: &mut Talk<'_>, (opcode, detail): (u8, u8), (window, modifiers): (u32, u16)) {
    let request = talk.request(opcode, detail).u32(window).u16(modifiers).u16(0);
    talk.send(request);
}

/// ボタンの受け身の掴みを重ねて置き、押して届き先を聞く。画面の中央のポインタは 2 の上。
fn passive_buttons(talk: &mut Talk<'_>) {
    windows(talk);
    let [one, two, five] = [1, 2, 5].map(|number| talk.id(number));
    let root = talk.root;
    let (x, y) = (500, 370);
    for (window, owner) in [(two, 0), (two, 1), (one, 0), (one, 1), (root, 0), (five, 0)] {
        button(talk, (window, owner), (1, 0x8000), 0x0C);
        click(talk, x, y);
        ungrab(talk, (29, 1), (window, 0x8000));
    }
    // 根に近い掴みが先。番号や修飾が合わなければ働かない。押すことを選ばない掴みでも、押したことは届く。
    button(talk, (two, 0), (0, 0x8000), 0);
    button(talk, (one, 0), (2, 0x8000), 0x0C);
    button(talk, (one, 0), (1, 4), 0x0C);
    click(talk, x, y);
    button(talk, (one, 1), (1, 0), 0x04);
    click(talk, x, y);
    // どれでもの掴みから一つの組を外す。
    ungrab(talk, (29, 1), (one, 0));
    ungrab(talk, (29, 1), (two, 0));
    click(talk, x, y);
    ungrab(talk, (29, 0), (two, 0x8000));
    click(talk, x, y);
    // 誤り。
    button(talk, (9, 0), (1, 0), 0);
    button(talk, (two, 2), (1, 0), 0);
    button(talk, (two, 0), (1, 0x200), 0);
    button(talk, (two, 0), (1, 0), 0x8000);
    ungrab(talk, (29, 1), (9, 0));
    ungrab(talk, (29, 1), (two, 0x200));
    for mode in [0, 7, 8] {
        let request = talk.request(35, mode).u32(0);
        talk.send(request);
    }
}

#[test]
fn passive_button_grabs_match_xvfb() {
    compare(Order::Little, passive_buttons);
    compare(Order::Big, passive_buttons);
}

/// キーの受け身の掴み。`a` は 38。焦点を移すと、調べる順が変わる。
fn passive_keys(talk: &mut Talk<'_>) {
    windows(talk);
    let [one, two, three] = [1, 2, 3].map(|number| talk.id(number));
    let root = talk.root;
    for (window, owner) in [(two, 0), (one, 1), (root, 0), (three, 0)] {
        key(talk, (window, owner), (38, 0x8000));
        typed(talk, "ab");
        ungrab(talk, (34, 38), (window, 0x8000));
    }
    key(talk, (one, 0), (0, 0));
    typed(talk, "aA");
    ungrab(talk, (34, 38), (one, 0x8000));
    typed(talk, "ab");
    ungrab(talk, (34, 0), (one, 0x8000));
    key(talk, (three, 0), (38, 1));
    for focus in [three, one, 0, 1] {
        let request = talk.request(42, 0).u32(focus).u32(0);
        talk.send(request);
        typed(talk, "aA");
    }
    // 焦点と掴むウィンドウが同じ能動の掴みと、掴み直し。
    let request = talk.request(42, 0).u32(three).u32(0);
    talk.send(request);
    for _ in 0..2 {
        keyboard(talk, (three, 0, 0, [1, 1]));
    }
    release(talk, 32, 0);
    // 誤り。
    key(talk, (two, 0), (7, 0));
    key(talk, (two, 0), (38, 0x200));
    key(talk, (9, 0), (38, 0));
    key(talk, (two, 2), (38, 0));
    ungrab(talk, (34, 3), (two, 0));
    ungrab(talk, (34, 38), (9, 0));
}

#[test]
fn passive_key_grabs_match_xvfb() {
    compare(Order::Little, passive_keys);
    compare(Order::Big, passive_keys);
}
