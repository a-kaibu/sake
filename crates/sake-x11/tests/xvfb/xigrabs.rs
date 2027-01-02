//! `XIGrabDevice` と `XIUngrabDevice` を本物と比べる。

use super::*;
use super::xinput::{XINPUT, version, watched};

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

/// `GrabPointer`。
fn grab_core(talk: &mut Talk<'_>, window: u32) {
    let request = talk.request(26, 0).u32(window).u16(0x000C).u8(1).u8(1).u32(0).u32(0).u32(0);
    talk.send(request);
}

/// `UngrabPointer`。
fn ungrab_core(talk: &mut Talk<'_>) {
    let request = talk.request(27, 0).u32(0);
    talk.send(request);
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
    grab_core(talk, own);
    ungrab(talk, 2);
    grab_core(talk, own);
    grab(talk, (own, 2), (0, motion));
    // 中核の掴みは `XIUngrabDevice` では放せない。
    ungrab(talk, 2);
    grab(talk, (own, 2), (0, motion));
    ungrab_core(talk);
    // `XIGrabDevice` の掴みは `UngrabPointer` でも放せる。
    grab(talk, (own, 2), (0, motion));
    ungrab_core(talk);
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
