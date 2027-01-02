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
