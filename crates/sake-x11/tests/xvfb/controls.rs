//! ベル、ポインタの加速、画面の保護、鍵盤の設定の比較。

use super::*;

fn ask(talk: &mut Talk<'_>, opcode: u8) {
    let request = talk.request(opcode, 0);
    talk.send(request);
}

/// ポインタの加速と、画面の保護の設定を変えて読む。
fn settings(talk: &mut Talk<'_>) {
    ask(talk, 106);
    for (numbers, flags) in [([3_u16, 2, 9], [1_u8, 1]), ([0, 5, 0], [1, 0]), ([7, 7, 7], [0, 0]), ([0xFFFF, 0xFFFF, 0xFFFF], [1, 1]), ([1, 0, 1], [1, 1]), ([0xFFFE, 1, 1], [1, 1]), ([1, 1, 0xFFF0], [0, 1]), ([1, 1, 1], [2, 0]), ([1, 1, 1], [1, 3])] {
        let request = numbers.iter().fold(talk.request(105, 0), |request, &number| request.u16(number)).u8(flags[0]).u8(flags[1]);
        talk.send(request);
        ask(talk, 106);
    }
    ask(talk, 108);
    for (times, flags) in [([30_u16, 5_u16], [0_u8, 0_u8]), ([0, 0], [2, 2]), ([0xFFFF, 0xFFFF], [1, 1]), ([0xFFFE, 1], [0, 0]), ([1, 0xFF00], [0, 0]), ([1, 1], [3, 0]), ([1, 1], [0, 4])] {
        let request = talk.request(107, 0).u16(times[0]).u16(times[1]).u8(flags[0]).u8(flags[1]).u16(0);
        talk.send(request);
        ask(talk, 108);
    }
    for (opcode, data) in [(104, 0), (104, 100), (104, 156), (104, 101), (104, 155), (115, 0), (115, 1), (115, 2)] {
        let request = talk.request(opcode, data);
        talk.send(request);
    }
    for opcode in [103, 104, 106, 108] {
        let request = talk.request(opcode, 0).u32(0);
        talk.send(request);
    }
}

#[test]
fn pointer_and_screen_saver_settings_match_xvfb() {
    compare(Order::Little, settings);
    compare(Order::Big, settings);
}

/// 鍵盤の設定を一つずつと、まとめて変えて読む。
fn keyboard(talk: &mut Talk<'_>) {
    ask(talk, 103);
    let changes: [(u32, &[u32]); 24] = [
        (0x01, &[30]),
        (0x02, &[70]),
        (0x04, &[1000]),
        (0x08, &[250]),
        (0x0F, &[0xFF, 0xFF, 0xFFFF, 0xFFFF]),
        (0x01, &[101]),
        (0x02, &[0xFE]),
        (0x04, &[0xFFFE]),
        (0x08, &[0x8000]),
        (0x03, &[10, 200]),
        (0x80, &[0]),
        (0x80, &[2]),
        (0x80, &[3]),
        (0xC0, &[38, 0]),
        (0xC0, &[39, 1]),
        (0xC0, &[66, 1]),
        (0xC0, &[66, 2]),
        (0xC0, &[38, 2]),
        (0xC0, &[7, 1]),
        (0x40, &[38]),
        (0x10, &[1]),
        (0x30, &[33, 1]),
        (0x20, &[2]),
        (0x200, &[0]),
    ];
    for (chosen, values) in changes {
        let request = values.iter().fold(talk.request(102, 0).u32(chosen), |request, &value| request.u32(value));
        talk.send(request);
        ask(talk, 103);
    }
}

#[test]
fn keyboard_settings_match_xvfb() {
    compare(Order::Little, keyboard);
    compare(Order::Big, keyboard);
}
