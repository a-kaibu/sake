//! XKB の要求と出来事。

use super::*;

const XKB: u8 = 135;
/// `XkbUseCoreKbd`。
const CORE: u16 = 0x0100;

fn used(talk: &mut Talk<'_>) {
    let request = talk.request(XKB, 0).u16(1).u16(0);
    talk.send(request);
}

/// `XkbGetMap` の全ての部分 `full` と一部 `partial`。`ranges` は (型・記号・動作・振る舞い・明示・修飾・仮の修飾) の (始め, 数)。
struct Map {
    device: u16,
    full: u16,
    partial: u16,
    ranges: [(u8, u8); 7],
    virtual_mods: u16,
}

impl Map {
    fn send(&self, talk: &mut Talk<'_>) {
        let [types, syms, acts, behaviors, explicit, modmap, vmodmap] = self.ranges;
        let mut request = talk.request(XKB, 8).u16(self.device).u16(self.full).u16(self.partial);
        for (first, count) in [types, syms, acts, behaviors] {
            request = request.u8(first).u8(count);
        }
        request = request.u16(self.virtual_mods);
        for (first, count) in [explicit, modmap, vmodmap] {
            request = request.u8(first).u8(count);
        }
        talk.send(request.u16(0));
    }
}

fn mapped(talk: &mut Talk<'_>) {
    used(talk);
    let none = [(0, 0); 7];
    Map { device: CORE, full: 0xFF, partial: 0, ranges: none, virtual_mods: 0 }.send(talk);
    for part in 0..8 {
        Map { device: CORE, full: 1 << part, partial: 0, ranges: none, virtual_mods: 0 }.send(talk);
    }
    let ranges = [(2, 5), (36, 20), (10, 100), (30, 60), (40, 100), (36, 40), (60, 150)];
    Map { device: 3, full: 0, partial: 0xFF, ranges, virtual_mods: 0x0005 }.send(talk);
    Map { device: 0x0400, full: 0, partial: 0xFF, ranges: none.map(|_| (8, 0)), virtual_mods: 0 }.send(talk);
    // 範囲の外、旗の重なりと知らない旗、装置の違い。
    for ranges in [[(20, 10); 7], [(8, 0), (200, 100), (8, 1), (8, 1), (8, 1), (8, 1), (8, 1)], [(0, 1), (5, 3), (8, 1), (8, 1), (8, 1), (8, 1), (8, 1)], [(0, 1), (8, 1), (7, 1), (8, 1), (8, 1), (8, 1), (8, 1)]] {
        Map { device: CORE, full: 0, partial: 0xFF, ranges, virtual_mods: 0 }.send(talk);
    }
    for (device, full, partial) in [(CORE, 3, 1), (CORE, 0x100, 0), (CORE, 0, 0x200), (2, 1, 0), (9, 1, 0), (0x0200, 1, 0), (5, 1, 0), (7, 1, 0)] {
        Map { device, full, partial, ranges: none, virtual_mods: 0 }.send(talk);
    }
}

fn named(talk: &mut Talk<'_>) {
    used(talk);
    let every = (0..14).map(|bit| 1_u32 << bit);
    for which in every.chain([0, 0x3FFF, 0x4000]) {
        let request = talk.request(XKB, 17).u16(CORE).u16(0).u32(which);
        talk.send(request);
    }
}

fn described(talk: &mut Talk<'_>) {
    used(talk);
    for (groups, all, first, count) in [(0xF_u8, 1_u8, 0_u16, 0_u16), (0, 0, 3, 5), (5, 0, 0, 0), (1, 0, 100, 100)] {
        let request = talk.request(XKB, 10).u16(CORE).u8(groups).u8(all).u16(first).u16(count);
        talk.send(request);
    }
    for which in [0xFFFF_FFFF_u32, 0, 0x0000_0805] {
        let request = talk.request(XKB, 13).u16(CORE).u16(0).u32(which);
        talk.send(request);
    }
    for (minor, device) in [(4, CORE), (6, CORE), (12, CORE), (6, 2), (4, 11)] {
        let request = talk.request(XKB, minor).u16(device).u16(0);
        talk.send(request);
    }
}

fn flagged(talk: &mut Talk<'_>) {
    // 始める前の要求は誤り。
    let early = talk.request(XKB, 4).u16(CORE).u16(0);
    talk.send(early);
    for (major, minor) in [(2_u16, 0_u16), (0, 65), (1, 0)] {
        let request = talk.request(XKB, 0).u16(major).u16(minor);
        talk.send(request);
    }
    for (change, value, controls, automatic, values) in [(1_u32, 1_u32, 0_u32, 0_u32, 0_u32), (0, 0, 0, 0, 0), (4, 4, 3, 1, 1), (4, 0, 0, 0, 0), (0x20, 0, 0, 0, 0), (1, 2, 0, 0, 0)] {
        let request = talk.request(XKB, 21).u16(CORE).u16(0).u32(change).u32(value).u32(controls).u32(automatic).u32(values);
        talk.send(request);
    }
}

/// 修飾の変化を知らせるように選んで、打って押す。
fn watched(talk: &mut Talk<'_>) {
    used(talk);
    opened(talk, &[(1, 0, 0, 0, 100, 100, 0, 0x0000_000F)], &[1]);
    // `StateNotify` を詳しく選ぶ: 変える旗と値。
    let select = talk.request(XKB, 1).u16(CORE).u16(4).u16(0).u16(0).u16(0).u16(0).u16(0x3FFF).u16(0x3FFF);
    talk.send(select);
    talk.sync();
    talk.click(40, 40);
    talk.type_text("aB");
    talk.press(&["ctrl+a", "Enter"]);
    talk.sync();
    let state = talk.request(XKB, 4).u16(CORE).u16(0);
    talk.send(state);
}

#[test]
fn xkb_maps_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, mapped);
    }
}

#[test]
fn xkb_names_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, named);
        compare(order, described);
    }
}

#[test]
fn xkb_client_flags_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, flagged);
    }
}

#[test]
fn xkb_state_events_match_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, watched);
    }
}

/// `XkbGetDeviceInfo` と XInput 1 の `XListInputDevices`。
fn devices(talk: &mut Talk<'_>) {
    used(talk);
    let mut asked = Vec::new();
    for device in [CORE, 0x0200, 2, 3, 4, 5, 6, 7, 9] {
        for wanted in [0_u16, 1, 2, 4, 8, 0x10, 0x1E] {
            asked.push((device, wanted, 1_u8, 0_u8, 0_u8, 0x0500_u16, 0x0400_u16));
        }
    }
    for (first, count) in [(2, 3), (8, 5), (0, 0), (9, 1)] {
        asked.push((4, 2, 0, first, count, 0x0500, 0x0400));
    }
    for (class, id) in [(0x0300, 0x0400), (0, 0x0400), (0x0500, 0x0500), (4, 0x0400), (0, 0), (0x0500, 0), (0x0300, 0x0600), (4, 0)] {
        asked.push((3, 0x10, 0, 0, 0, class, id));
    }
    for (device, wanted, all, first, count, class, id) in asked {
        let request = talk.request(XKB, 24).u16(device).u16(wanted).u8(all).u8(first).u8(count).u8(0).u16(class).u16(id);
        talk.send(request);
    }
    let request = talk.request(131, 2);
    talk.send(request);
    for minor in [3, 4] {
        for device in [0_u8, 1, 2, 3, 4, 5, 6, 7, 9] {
            // 閉じるのは中核の装置でもよい。
            let request = talk.request(131, minor).u8(device).u8(0).u16(0);
            talk.send(request);
        }
    }
}

#[test]
fn xkb_device_information_matches_xvfb() {
    for order in [Order::Little, Order::Big] {
        compare(order, devices);
    }
}
