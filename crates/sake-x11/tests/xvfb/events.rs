//! 出入り・キー・選択・座標・属性の比較。

use super::*;

pub(super) const ENTER_LEAVE: u32 = (1 << 4) | (1 << 5);

pub(super) const MOTION: u32 = 1 << 6;

/// 出入りと動きを選んだ、入れ子と兄弟のウィンドウの上を動く。
pub(super) fn crossings(talk: &mut Talk<'_>) {
    let all = ENTER_LEAVE | MOTION;
    create(talk, (1, 0, 100, 100, 300, 200, 2, all));
    create(talk, (2, 1, 20, 20, 120, 100, 1, all));
    create(talk, (3, 2, 10, 10, 50, 40, 0, all | PRESS | RELEASE));
    create(talk, (4, 1, 160, 20, 100, 100, 0, all | PRESS));
    create(talk, (5, 4, 10, 10, 30, 30, 0, 0));
    for number in [2, 3, 4, 5, 1] {
        on(talk, 8, number);
    }
    talk.sync();
    for (x, y) in [(140, 140), (125, 190), (290, 130), (280, 140), (110, 250), (900, 700), (140, 140)] {
        talk.click(x, y);
    }
    // ポインタの下のウィンドウが消えたり現れたりしても、出入りを知らせる。
    on(talk, 10, 3);
    talk.sync();
    on(talk, 8, 3);
    talk.sync();
    on(talk, 4, 2);
    talk.sync();
    on(talk, 4, 1);
}

/// キーの割り当てを聞き、入れ子のウィンドウの上で打つ。
pub(super) fn keys(talk: &mut Talk<'_>) {
    for (first, count) in [(8, 248), (38, 3), (255, 1), (9, 0), (7, 1), (200, 100)] {
        let request = talk.request(101, 0).u8(first).u8(count).u16(0);
        talk.send(request);
    }
    let request = talk.request(119, 0);
    talk.send(request);
    const KEYS: u32 = 3;
    create(talk, (1, 0, 400, 300, 300, 200, 2, KEYS));
    create(talk, (2, 1, 50, 50, 150, 100, 1, 0));
    create(talk, (3, 2, 10, 10, 50, 40, 0, KEYS & 1));
    for number in [2, 3, 1] {
        on(talk, 8, number);
    }
    talk.sync();
    let every: String = (b' '..=b'~').map(char::from).collect();
    talk.click(520, 420);
    talk.type_text(&every);
    // 押下だけを選んだウィンドウの上では、離したことは親が受ける。
    talk.click(470, 370);
    talk.type_text("aB");
    // 文字を持たないキーと、押しながら打つ組。
    talk.press(&["Enter", "Tab", "Escape", "Backspace", "Delete", "Up", "Down", "Left", "Right", "Home", "End", "PageUp", "PageDown"]);
    talk.press(&["ctrl+a", "shift+Tab", "alt+x", "ctrl+shift+1", "ctrl+alt+shift+Enter"]);
    talk.click(900, 700);
    talk.type_text("z");
}

/// 画面の中央を覆いうるウィンドウを作り、順不同に見せたり隠したり捨てたりする。
pub(super) fn stacked(talk: &mut Talk<'_>, seed: u32) {
    let mut dice = Dice(seed);
    for number in 1..=8 {
        let parent = if dice.below(2) == 0 { 0 } else { dice.below(number) };
        let (x, y) = if parent == 0 { (i16::try_from(dice.below(30)).unwrap().wrapping_add(480), i16::try_from(dice.below(30)).unwrap().wrapping_add(350)) } else { (dice.near(30), dice.near(30)) };
        let size = |dice: &mut Dice| u16::try_from(dice.below(60).wrapping_add(10)).unwrap();
        let (width, height) = (size(&mut dice), size(&mut dice));
        create(talk, (number, parent, x, y, width, height, 1, ENTER_LEAVE | EXPOSURE));
    }
    for _ in 0..40 {
        let number = dice.below(8).wrapping_add(1);
        on(talk, if dice.below(3) == 0 { 10 } else { 8 }, number);
    }
}

/// 横に並べた二つの窓。
fn side_by_side(talk: &mut Talk<'_>) -> (u32, u32) {
    create(talk, (1, 0, 10, 10, 50, 50, 0, 0));
    create(talk, (2, 0, 70, 10, 50, 50, 0, 0));
    (talk.id(1), talk.id(2))
}

/// 選択の持ち主を移し、古い持ち主のウィンドウを捨てる。二つ目の接続は無いので、知らせは持ち主を外す時に届く。
pub(super) fn selections(talk: &mut Talk<'_>) {
    let (first, second) = side_by_side(talk);
    // PRIMARY (1) と SECONDARY (2)。
    for (window, atom, time) in [
        (0, 1, 0),
        (first, 1, 0),
        (second, 1, 0),
        (first, 1, 1),
        (first, 2, 0),
        (0, 1, 0),
        (first, 1, 0),
        (first, 9999, 0),
        (5, 1, 0),
    ] {
        let request = talk.request(22, 0).u32(window).u32(atom).u32(time);
        talk.send(request);
        ask_owner(talk, 1);
        ask_owner(talk, 2);
    }
    ask_owner(talk, 0);
    ask_owner(talk, 9999);
    on(talk, 4, 1);
    ask_owner(talk, 1);
    ask_owner(talk, 2);
}

/// 持ち主の無い選択と持ち主のある選択の変換を頼み、知らせを受ける。引数の誤りも聞く。
pub(super) fn conversions(talk: &mut Talk<'_>) {
    let (first, second) = side_by_side(talk);
    let convert = |talk: &mut Talk<'_>, [requestor, selection, target, property, time]: [u32; 5]| {
        let request = talk.request(24, 0).u32(requestor).u32(selection).u32(target).u32(property).u32(time);
        talk.send(request);
    };
    // PRIMARY (1)。target は STRING (31)、property は CUT_BUFFER0 (9) か None。
    convert(talk, [first, 1, 31, 9, 0]);
    convert(talk, [first, 1, 31, 0, 12345]);
    let request = talk.request(22, 0).u32(second).u32(1).u32(0);
    talk.send(request);
    convert(talk, [first, 1, 31, 9, 0]);
    convert(talk, [second, 1, 31, 0, 7]);
    for wrong in [[5, 1, 31, 9, 0], [first, 9999, 31, 9, 0], [first, 1, 0, 9, 0], [first, 1, 31, 9999, 0], [first, 0, 31, 9, 0]] {
        convert(talk, wrong);
    }
}

pub(super) fn ask_owner(talk: &mut Talk<'_>, atom: u32) {
    let request = talk.request(23, 0).u32(atom);
    talk.send(request);
}

/// 重なる子と孫の上の点を、ポインタと座標の変換で聞く。
pub(super) fn positions(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 100, 100, 300, 200, 2, 0));
    create(talk, (2, 1, 20, 20, 120, 100, 3, 0));
    create(talk, (3, 1, 60, 40, 120, 100, 0, 0));
    create(talk, (4, 2, 5, 5, 40, 30, 1, 0));
    create(talk, (5, 1, 0, 0, 300, 200, 0, 0));
    for number in [1, 2, 3, 4] {
        on(talk, 8, number);
    }
    let windows = [talk.root, talk.id(1), talk.id(2), talk.id(3), talk.id(4), talk.id(5)];
    for (x, y) in [(5, 5), (125, 125), (131, 131), (170, 150), (250, 250), (399, 299)] {
        talk.click(x, y);
        for window in windows {
            let request = talk.request(38, 0).u32(window);
            talk.send(request);
            for destination in [talk.root, talk.id(1), talk.id(2)] {
                let request = talk.request(40, 0).u32(window).u32(destination).i16(x.wrapping_sub(100)).i16(y.wrapping_sub(100));
                talk.send(request);
            }
        }
        // 次の入力は別の接続から届くので、ここまでの要求が済むのを待つ。
        talk.sync();
    }
    for window in [0, 5] {
        let request = talk.request(38, 0).u32(window);
        talk.send(request);
        let request = talk.request(40, 0).u32(talk.root).u32(window).i16(0).i16(0);
        talk.send(request);
    }
}

/// 属性を指定して作り、変え、見せた状態と一緒に聞く。
pub(super) fn window_attributes(talk: &mut Talk<'_>) {
    create(talk, (1, 0, 10, 10, 100, 100, 0, EXPOSURE));
    create(talk, (2, 1, 10, 10, 20, 20, 0, 0));
    // InputOnly。
    let request = talk.request(1, 0).u32(talk.id(3)).u32(talk.id(1)).i16(0).i16(0).u16(5).u16(5).u16(0).u16(2).u32(0).u32(0x200).u32(1);
    talk.send(request);
    // bit-gravity・win-gravity・backing-store・planes・pixel・save-under・do-not-propagate。
    let request = talk.request(2, 0).u32(talk.id(2)).u32(0x15F0).u32(3).u32(9).u32(2).u32(0x1234).u32(0x56).u32(1).u32(0x4F);
    talk.send(request);
    let windows = [talk.root, talk.id(1), talk.id(2), talk.id(3), 0];
    for number in [0, 2, 1] {
        if number != 0 {
            on(talk, 8, number);
        }
        for window in windows {
            let request = talk.request(3, 0).u32(window);
            talk.send(request);
        }
    }
}

#[test]
fn keyboard_matches_xvfb() {
    compare(Order::Little, keys);
    compare(Order::Big, keys);
}

/// 重なり合うウィンドウを、ポインタのある所 (画面の中央) の近くで出し入れする。
#[test]
fn crossing_events_match_xvfb() {
    compare(Order::Little, crossings);
    compare(Order::Big, crossings);
}

#[test]
fn shuffled_windows_under_the_pointer_match_xvfb() {
    for seed in 1..=40_u32 {
        compare(Order::Little, |talk| {
            let request = talk.request(2, 0).u32(talk.root).u32(0x800).u32(ENTER_LEAVE);
            talk.send(request);
            stacked(talk, seed.wrapping_mul(1_640_531));
        });
    }
}

#[test]
fn window_attributes_match_xvfb() {
    compare(Order::Little, window_attributes);
    compare(Order::Big, window_attributes);
}

#[test]
fn selection_conversions_match_xvfb() {
    compare(Order::Little, conversions);
    compare(Order::Big, conversions);
}

#[test]
fn selection_owners_match_xvfb() {
    compare(Order::Little, selections);
    compare(Order::Big, selections);
}

#[test]
fn pointer_and_coordinates_match_xvfb() {
    compare(Order::Little, positions);
    compare(Order::Big, positions);
}
