//! 弧を描く要求と塗る要求を本物と比べる。

use super::*;
use super::pictures::{ask_image, canvas};

/// (x, y, 幅, 高さ, 始めの角度, 回る角度)。
type Shape = (i16, i16, u16, u16, i16, i16);

/// 地を塗り直して弧を描き、読み戻す。
fn drawn(talk: &mut Talk<'_>, [first, blank]: [u32; 2], (opcode, context): (u8, u32), (x, y, width, height, start, sweep): Shape) {
    let clear = talk.request(70, 0).u32(first).u32(blank).i16(0).i16(0).u16(40).u16(40);
    talk.send(clear);
    let request = talk.request(opcode, 0).u32(first).u32(context).i16(x).i16(y).u16(width).u16(height).i16(start).i16(sweep);
    talk.send(request);
    ask_image(talk, first, (0, 0), (40, 40), u32::MAX);
}

const SIZES: [(u16, u16); 14] = [(0, 0), (0, 7), (9, 0), (1, 1), (1, 6), (2, 2), (5, 5), (20, 20), (21, 21), (30, 13), (13, 30), (31, 17), (6, 35), (38, 3)];
const FULL: i16 = 360 * 64;
const ANGLES: [(i16, i16); 14] = [(0, FULL), (0, 32000), (0, 5760), (5760, 5760), (0, 0), (100, 200), (2880, 11520), (-2000, 9000), (7000, -5000), (17280, 11520), (2830, 60), (11520, -23040), (20000, 20000), (1440, -FULL)];

/// 大きさと角度の組を全部描く。
fn shapes(talk: &mut Talk<'_>, ids: [u32; 2], how: (u8, u32)) {
    for (width, height) in SIZES {
        for (start, sweep) in ANGLES {
            drawn(talk, ids, how, (4, 3, width, height, start, sweep));
        }
    }
    // はみ出る弧。
    drawn(talk, ids, how, (-20, -10, 90, 60, 0, FULL));
    drawn(talk, ids, how, (-300, 10, 700, 700, 3000, 4000));
}

/// 白の地に描く二つの GC を作り、二つ目の属性 `bit` を `value` にして、二つで全部の弧を描く。短い要求も送る。
fn painted(talk: &mut Talk<'_>, opcode: u8, (bit, value): (u32, u32)) {
    let (first, [blank, plain, other]) = canvas(talk, 0x45, [[3, 0, 1], [6, 0x00FF_00FF, 1], [6, 0x0000_FF00, 1]]);
    let request = talk.request(56, 0).u32(other).u32(bit).u32(value);
    talk.send(request);
    for context in [plain, other] {
        shapes(talk, [first, blank], (opcode, context));
    }
    let short = talk.request(opcode, 0).u32(first).u32(plain).i16(1).i16(1);
    talk.send(short);
}

#[test]
fn thin_arcs_match_xvfb() {
    // 二つ目は xor の GC (同じ画素を二度描くと戻る)。
    compare(Order::Little, |talk| painted(talk, 68, (1, 6)));
    compare(Order::Big, |talk| painted(talk, 68, (1, 6)));
}

#[test]
fn filled_arcs_match_xvfb() {
    // 二つ目は arc-mode が Chord の GC。
    compare(Order::Little, |talk| painted(talk, 71, (0x40_0000, 0)));
    compare(Order::Big, |talk| painted(talk, 71, (0x40_0000, 0)));
}
