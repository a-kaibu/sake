//! XInput2 の要求を本物と比べる。

use super::*;

const XINPUT: u8 = 131;

fn named(talk: &mut Talk<'_>, name: &[u8]) {
    let length = u16::try_from(name.len()).expect("名前の長さ");
    let request = talk.request(98, 0).u16(length).u16(0).padded(name);
    talk.send(request);
}

fn version(talk: &mut Talk<'_>, major: u16, minor: u16) {
    let request = talk.request(XINPUT, 47).u16(major).u16(minor);
    talk.send(request);
}

fn device(talk: &mut Talk<'_>, id: u16) {
    let request = talk.request(XINPUT, 48).u16(id).u16(0);
    talk.send(request);
}

fn client_pointer(talk: &mut Talk<'_>, window: u32) {
    let request = talk.request(XINPUT, 45).u32(window);
    talk.send(request);
}

fn asked(talk: &mut Talk<'_>) {
    for name in [&b"XInputExtension"[..], b"Generic Event Extension", b"XInputExtensio"] {
        named(talk, name);
    }
    let request = talk.request(XINPUT, 1).u16(15).u16(0).padded(b"XInputExtension");
    talk.send(request);
    let request = talk.request(128, 0).u16(1).u16(0);
    talk.send(request);
    // 2.2 より前の版を頼んだ後は、下げられない。
    for (major, minor) in [(1, 0), (2, 0), (2, 1), (2, 0), (2, 1), (2, 4), (3, 0), (2, 2), (2, 0)] {
        version(talk, major, minor);
    }
}

fn devices(talk: &mut Talk<'_>) {
    version(talk, 2, 4);
    for id in [0, 1, 2, 3, 4, 5, 6, 7, 8, 200] {
        device(talk, id);
    }
    // 軸の値はポインタの位置。
    let request = talk.request(41, 0).u32(0).u32(talk.root).i16(0).i16(0).u16(0).u16(0).i16(37).i16(53);
    talk.send(request);
    device(talk, 0);
}

fn pointers(talk: &mut Talk<'_>) {
    version(talk, 2, 4);
    let own = talk.id(1);
    for window in [0, talk.root, 5, own] {
        client_pointer(talk, window);
    }
    opened(talk, &[(1, 0, 0, 0, 20, 20, 0, 0)], &[]);
    // ウィンドウや資源を持つ接続が、ポインタの要る要求を出すまでは決まっていない。
    for window in [0, own] {
        client_pointer(talk, window);
    }
    let request = talk.request(38, 0).u32(talk.root);
    talk.send(request);
    for window in [0, own] {
        client_pointer(talk, window);
    }
}

#[test]
fn xinput_queries_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, asked);
        compare(order, devices);
        compare(order, pointers);
    }
}

/// `XISelectEvents`。組は装置と、旗の 4 バイトの列。
fn select(talk: &mut Talk<'_>, window: u32, masks: &[(u16, &[u8])]) {
    let count = u16::try_from(masks.len()).expect("選びの数");
    let mut request = talk.request(XINPUT, 46).u32(window).u16(count).u16(0);
    for (device, mask) in masks {
        let words = u16::try_from(mask.len() / 4).expect("旗の長さ");
        request = request.u16(*device).u16(words).padded(mask);
    }
    talk.send(request);
}

fn selecting(talk: &mut Talk<'_>) {
    version(talk, 2, 4);
    let own = talk.id(1);
    opened(talk, &[(1, 0, 0, 0, 20, 20, 0, 0)], &[]);
    let motion: &[u8] = &[0x40, 0, 0, 0];
    for window in [talk.root, own, 5] {
        select(talk, window, &[(1, motion)]);
    }
    for device in [0, 1, 2, 7, 8] {
        select(talk, own, &[(device, motion)]);
        select(talk, own, &[(device, &[])]);
    }
    // 階層の知らせは全ての装置だけ、生の入力は根だけ。
    for window in [talk.root, own] {
        for (device, mask) in MASKS {
            select(talk, window, &[(*device, *mask)]);
        }
    }
}

/// (装置, 旗): 組み合わせの決まりに当たるものと、知らない旗。
const MASKS: &[(u16, &[u8])] = &[
    (0, &[0, 0x08, 0, 0]),
    (2, &[0, 0x08, 0, 0]),
    (0, &[0, 0x20, 0, 0]),
    (0, &[0, 0, 0x04, 0]),
    (0, &[0, 0, 0x1C, 0]),
    (0, &[0, 0, 0, 0x08]),
    (0, &[0, 0, 0, 0x38]),
    (0, &[0, 0, 0, 0xC0]),
    (0, &[0, 0, 0, 0xC0, 1, 0, 0, 0]),
    (0, &[0, 0, 0, 0x40, 0, 0, 0, 0]),
    (0, &[0, 0, 0, 0, 2, 0, 0, 0]),
    (0, &[0, 0, 0, 0, 0, 0x80, 0, 0]),
];

fn located(talk: &mut Talk<'_>) {
    version(talk, 2, 4);
    let own = talk.id(1);
    opened(talk, &[(1, 0, 10, 20, 40, 40, 2, 0), (2, 1, 5, 5, 10, 10, 0, 0)], &[1, 2]);
    let request = talk.request(41, 0).u32(0).u32(talk.root).i16(0).i16(0).u16(0).u16(0).i16(19).i16(30);
    talk.send(request);
    for (window, device) in [(talk.root, 2), (own, 2), (talk.id(2), 2), (own, 3), (own, 4), (own, 6), (own, 9), (5, 2)] {
        let request = talk.request(XINPUT, 40).u32(window).u16(device).u16(0);
        talk.send(request);
    }
}

fn property(talk: &mut Talk<'_>, device: u16, property: u32, kind: u32, offset: u32, length: u32) {
    let request = talk.request(XINPUT, 59).u16(device).u16(0).u32(property).u32(kind).u32(offset).u32(length);
    talk.send(request);
}

fn properties(talk: &mut Talk<'_>) {
    version(talk, 2, 4);
    for device in 2..=7 {
        for atom in [112, 114, 223, 224, 225, 226, 227, 1] {
            property(talk, device, atom, 0, 0, 100);
        }
    }
    for (kind, offset, length) in [(19, 0, 100), (113, 0, 100), (113, 3, 2), (113, 9, 2), (113, 10, 2), (0, 0, 0), (999, 0, 1)] {
        property(talk, 2, 114, kind, offset, length);
    }
    property(talk, 2, 9999, 0, 0, 1);
    property(talk, 9, 112, 0, 0, 1);
}

#[test]
fn xinput_selections_and_properties_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, selecting);
        compare(order, located);
        compare(order, properties);
    }
}

/// 装置の入力を、選んだ形ごとに比べる。`devices` を選んだウィンドウ (`root` なら根) に、`core` の中核の出来事も選ぶ。
fn watched(talk: &mut Talk<'_>, device: u16, on_root: bool, core: u32) {
    version(talk, 2, 4);
    opened(talk, &[(1, 0, 10, 10, 100, 100, 0, core), (2, 1, 20, 20, 30, 30, 0, 0)], &[1, 2]);
    // 装置の変化・キー・ボタン・動き・出入り・焦点。
    let events: &[u8] = &[0xFE, 0x07, 0, 0];
    let window = if on_root { talk.root } else { talk.id(1) };
    select(talk, window, &[(device, events)]);
    talk.sync();
}

fn pointed(talk: &mut Talk<'_>) {
    for at in [(20, 20), (40, 40), (500, 500), (60, 60)] {
        talk.click(at.0, at.1);
    }
}

#[test]
fn xinput_pointer_events_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        for (device, on_root, core) in [(0, false, 0), (1, false, 0), (1, false, 0x0020_007F), (0, true, 0)] {
            compare(order, |talk| {
                watched(talk, device, on_root, core);
                pointed(talk);
            });
        }
    }
}

fn typed(talk: &mut Talk<'_>) {
    talk.click(40, 40);
    talk.type_text("aB");
    talk.press(&["ctrl+a", "Enter"]);
}

/// `SetInputFocus` と `WarpPointer`。
fn focused(talk: &mut Talk<'_>) {
    for (revert, target) in [(1_u8, talk.id(1)), (2, talk.id(2)), (0, talk.root), (0, 1)] {
        let request = talk.request(42, revert).u32(target).u32(0);
        talk.send(request);
        talk.sync();
        talk.type_text("x");
    }
    for (x, y) in [(40, 40), (45, 45), (500, 500)] {
        let request = talk.request(41, 0).u32(0).u32(talk.root).i16(0).i16(0).u16(0).u16(0).i16(x).i16(y);
        talk.send(request);
        talk.sync();
    }
}

#[test]
fn xinput_key_and_focus_events_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        for (device, on_root, core) in [(0, false, 0), (1, false, 0), (1, false, 0x0020_007F), (0, true, 0)] {
            compare(order, |talk| {
                watched(talk, device, on_root, core);
                typed(talk);
            });
            compare(order, |talk| {
                watched(talk, device, on_root, core);
                focused(talk);
            });
        }
    }
}

/// ボタンを受け身で掴んだ時と、ポインタを能動で掴んだ時は、中核の出来事だけが掴んだ接続に届く。
fn grabbed(talk: &mut Talk<'_>) {
    let own = talk.id(1);
    let request = talk.request(28, 0).u32(own).u16(0x000C).u8(1).u8(1).u32(0).u32(0).u8(1).u8(0).u16(0x8000);
    talk.send(request);
    // 入力は別の接続から送るので、要求が済むのを待つ。
    talk.sync();
    talk.click(40, 40);
    let request = talk.request(29, 1).u32(own).u16(0x8000).u16(0);
    talk.send(request);
    // 入力は別の接続から送るので、要求が済むのを待つ。
    talk.sync();
    let request = talk.request(26, 0).u32(own).u16(0x007C).u8(1).u8(1).u32(0).u32(0).u32(0);
    talk.send(request);
    // 入力は別の接続から送るので、要求が済むのを待つ。
    talk.sync();
    talk.click(60, 60);
    talk.click(500, 500);
    let request = talk.request(27, 0).u32(0);
    talk.send(request);
    // 入力は別の接続から送るので、要求が済むのを待つ。
    talk.sync();
    talk.click(40, 40);
}

#[test]
fn xinput_events_under_grabs_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        for (device, core) in [(0, 0), (1, 0x7F)] {
            compare(order, |talk| {
                watched(talk, device, false, core);
                grabbed(talk);
            });
        }
    }
}

fn cursors(talk: &mut Talk<'_>) {
    version(talk, 2, 4);
    let own = talk.id(1);
    opened(talk, &[(1, 0, 0, 0, 20, 20, 0, 0)], &[]);
    for (window, cursor, device) in [(own, 0, 2), (talk.root, 0, 2), (own, 0, 3), (own, 0, 4), (own, 0, 9), (5, 0, 2), (own, 5, 2)] {
        let request = talk.request(XINPUT, 42).u32(window).u32(cursor).u16(device).u16(0);
        talk.send(request);
    }
}

#[test]
fn xinput_cursor_changes_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, cursors);
    }
}

/// `XIGrabDevice`。`(window, device)` を、`(owner_events, 旗)` で掴む。
fn grab(talk: &mut Talk<'_>, (window, device): (u32, u16), (owner, mask): (u8, &[u8])) {
    let words = u16::try_from(mask.len() / 4).expect("旗の長さ");
    let request = talk.request(XINPUT, 51).u32(window).u32(0).u32(0).u16(device).u8(1).u8(1).u8(owner).u8(0).u16(words).padded(mask);
    talk.send(request);
    // 入力は別の接続から送るので、要求が済むのを待つ。
    talk.sync();
}

fn ungrab(talk: &mut Talk<'_>, device: u16) {
    let request = talk.request(XINPUT, 52).u32(0).u16(device).u16(0);
    talk.send(request);
    talk.sync();
}

/// ポインタとキーボードを XInput2 で掴み、掴んだウィンドウの内と外で打つ。
fn xi_grabbed(talk: &mut Talk<'_>, owner: u8, mask: &[u8]) {
    let (own, child) = (talk.id(1), talk.id(2));
    talk.click(40, 40);
    for device in [2, 3] {
        grab(talk, (child, device), (owner, mask));
    }
    for at in [(25, 25), (60, 60), (500, 500), (30, 30)] {
        talk.click(at.0, at.1);
    }
    talk.type_text("a");
    // 掴み直しと、掴んでいるウィンドウの変更。
    grab(talk, (own, 2), (owner, mask));
    grab(talk, (own, 3), (owner, mask));
    talk.click(25, 25);
    talk.type_text("b");
    for device in [2, 3] {
        ungrab(talk, device);
    }
    talk.click(40, 40);
    talk.type_text("c");
}

#[test]
fn xinput_device_grabs_match_xvfb() {
    // 出入り・焦点まで全て、ボタンだけ、何も選ばない。
    let masks: [&[u8]; 3] = [&[0xFE, 0x07, 0, 0], &[0x30, 0, 0, 0], &[0, 0, 0, 0]];
    for order in [Order::Little, Order::Big] {
        for (device, core) in [(0, 0), (1, 0x0020_007F)] {
            for (owner, mask) in [(0, masks[0]), (1, masks[0]), (0, masks[1]), (1, masks[1]), (0, masks[2])] {
                compare(order, |talk| {
                    watched(talk, device, false, core);
                    xi_grabbed(talk, owner, mask);
                });
            }
        }
    }
}

/// 掴みの答えと誤り。中核の掴みと XInput2 の掴みは互いに替えられない。
fn xi_refused(talk: &mut Talk<'_>) {
    version(talk, 2, 4);
    let own = talk.id(1);
    opened(talk, &[(1, 0, 10, 10, 50, 50, 0, 0), (2, 0, 100, 100, 10, 10, 0, 0)], &[1]);
    let motion: &[u8] = &[0x40, 0, 0, 0];
    for (window, device) in [(talk.id(2), 2), (5, 2), (own, 0), (own, 1), (own, 9), (own, 200)] {
        grab(talk, (window, device), (0, motion));
    }
    grab(talk, (own, 2), (2, motion));
    grab(talk, (own, 2), (0, &[0, 0, 0, 0, 0, 0, 0, 0x80]));
    grab(talk, (own, 2), (0, motion));
    let core_pointer = talk.request(26, 0).u32(own).u16(0x000C).u8(1).u8(1).u32(0).u32(0).u32(0);
    talk.send(core_pointer);
    ungrab(talk, 2);
    let core_pointer = talk.request(26, 0).u32(own).u16(0x000C).u8(1).u8(1).u32(0).u32(0).u32(0);
    talk.send(core_pointer);
    grab(talk, (own, 2), (0, motion));
    // 中核の掴みは `XIUngrabDevice` では放せない。
    ungrab(talk, 2);
    grab(talk, (own, 2), (0, motion));
    let release = talk.request(27, 0).u32(0);
    talk.send(release);
    // `XIGrabDevice` の掴みは `UngrabPointer` でも放せる。
    grab(talk, (own, 2), (0, motion));
    let release = talk.request(27, 0).u32(0);
    talk.send(release);
    grab(talk, (own, 2), (0, motion));
    for device in [3, 0, 9] {
        ungrab(talk, device);
    }
}

#[test]
fn xinput_device_grab_replies_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, xi_refused);
    }
}
