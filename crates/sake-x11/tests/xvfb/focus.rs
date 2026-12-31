//! 入力の焦点の比較。

use super::*;

const SET: u8 = 42;
const GET: u8 = 43;

fn set(talk: &mut Talk<'_>, revert: u8, focus: u32, time: u32) {
    let request = talk.request(SET, revert).u32(focus).u32(time);
    talk.send(request);
    let request = talk.request(GET, 0);
    talk.send(request);
}

/// 焦点の知らせを選んだウィンドウの木で、焦点を移し、キーを打ち、ウィンドウを隠す。
fn focus(talk: &mut Talk<'_>) {
    // KeyPress・KeyRelease・EnterWindow・LeaveWindow・FocusChange。
    let events = 0x0020_0033;
    create(talk, (1, 0, 0, 0, 200, 200, 0, events));
    create(talk, (2, 1, 10, 10, 100, 100, 0, events));
    create(talk, (3, 2, 10, 10, 50, 50, 0, events));
    create(talk, (4, 1, 120, 10, 60, 60, 0, events));
    create(talk, (5, 1, 120, 120, 20, 20, 0, 0x0020_0000));
    let request = talk.request(2, 0).u32(talk.root).u32(0x800).u32(0x0020_0000);
    talk.send(request);
    let [top, middle, low, side, plain] = [1, 2, 3, 4, 5].map(|number| talk.id(number));
    let root = talk.root;
    // 見せていないウィンドウ、無いウィンドウ、知らない戻し先。
    set(talk, 0, top, 0);
    for number in [1, 2, 3, 4, 5] {
        on(talk, 8, number);
    }
    set(talk, 0, talk.id(9), 0);
    set(talk, 3, top, 0);
    // ポインタを下のウィンドウに置く。
    talk.sync();
    talk.click(25, 25);
    talk.sync();
    talk.type_text("a");
    for (revert, to) in [(0, middle), (1, low), (2, top), (0, side), (0, 0), (0, 1), (0, root), (2, middle), (1, 0), (0, side), (0, 0), (0, side)] {
        set(talk, revert, to, 0);
        talk.sync();
        talk.type_text("b");
    }
    // 焦点のウィンドウがキーを選んでいない。
    set(talk, 0, plain, 0);
    talk.sync();
    talk.type_text("c");
    // 未来と過去の時刻は何もしない。
    set(talk, 0, low, 0x7FFF_0000);
    set(talk, 0, low, 1);
    // 隠すと戻し先へ移る。
    for (revert, to) in [(2, low), (1, low), (0, low)] {
        set(talk, revert, to, 0);
        on(talk, 10, 2);
        let request = talk.request(GET, 0);
        talk.send(request);
        talk.sync();
        talk.type_text("d");
        on(talk, 8, 2);
    }
    // 掴みの間の焦点の移し替えと、掴みの放し。
    set(talk, 0, side, 0);
    let request = talk.request(31, 0).u32(middle).u32(0).u8(1).u8(1).u16(0);
    talk.send(request);
    talk.sync();
    talk.type_text("e");
    set(talk, 0, low, 0);
    talk.sync();
    talk.type_text("f");
    let request = talk.request(32, 0).u32(0);
    talk.send(request);
    talk.sync();
    talk.type_text("g");
    on(talk, 4, 1);
    let request = talk.request(GET, 0);
    talk.send(request);
}

#[test]
fn input_focus_matches_xvfb() {
    compare(Order::Little, focus);
    compare(Order::Big, focus);
}
