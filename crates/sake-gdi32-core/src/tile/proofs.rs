//! ビットマップの模様のブラシの証明。

use super::{Axis, Reading, Run, Step, lead, pixel, wrap};

/// 模様の中の位置: 任意の 8 ビットの座標・原点・大きさで、模様の中に入り、原点からの差とは大きさの倍数だけ違う。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn gdi_tile_wrap() {
    let (at, origin, size, times): (u8, i8, u8, i16) = kani::any();
    kani::assume(size > 0 && times >= -128 && times <= 383);
    let wrapped = wrap(u32::from(at), Axis { origin: i32::from(origin), size: u32::from(size) });
    assert!(wrapped < u32::from(size));
    let inside = wrapped.cast_signed();
    // 商 times は -128 から 383 に入るので、余りの形に書ける組は一つだけ。
    let rest = i32::from(at) - i32::from(origin) - i32::from(times) * i32::from(size);
    assert!(rest < 0 || rest >= i32::from(size) || rest == inside);
}

/// 行の始まり: 任意の 8 ビットの座標と原点、255 以下の幅、4 以下のバイト数で、行の中に入り、原点か右から始まる行は画素の先頭で、
/// 幅 4 以上の `Plain` は左から始まる行でも原点からの差のとおり。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn gdi_tile_lead() {
    let (left, origin, size): (u8, i8, u8) = kani::any();
    let step: u32 = kani::any();
    kani::assume(size > 0 && step >= 1 && step <= 4);
    let (left, origin, size) = (u32::from(left), i32::from(origin), u32::from(size));
    let reading = if kani::any() { Reading::Plain } else { Reading::Mixed };
    let start = lead(left, Axis { origin, size }, Step(step), reading);
    assert!(start < size * step);
    if i64::from(left) >= i64::from(origin) || (reading == Reading::Plain && size > 3) {
        assert_eq!(start, wrap(left, Axis { origin, size }) * step);
    }
}

/// 混ぜ方の読み方: 三項の ROP の番号と ROP2 の形は、同じ混ぜ方なら同じ読み方。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_tile_readings() {
    let mode: u32 = kani::any();
    let same: [u8; 16] = [0x00, 0x05, 0x0A, 0x0F, 0x50, 0x55, 0x5A, 0x5F, 0xA0, 0xA5, 0xAA, 0xAF, 0xF0, 0xF5, 0xFA, 0xFF];
    if mode >= 1 && mode <= 16 {
        assert_eq!(Reading::of_rop2(mode), Reading::of_rop3(same[(mode - 1) as usize]));
    } else {
        assert_eq!(Reading::of_rop2(mode), Reading::Mixed);
    }
}

/// 模様の画素: 三画素の任意の 24 ビットの行で、どのバイトの位置から読んでも、行のバイトを折り返して続けて読んだ 3 バイト。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_tile_pixel() {
    let bytes: [u8; 9] = kani::any();
    let mut row = [0u32; 3];
    let mut at = 0;
    while at < 3 {
        row[at] = u32::from_le_bytes([bytes[at * 3], bytes[at * 3 + 1], bytes[at * 3 + 2], 0]);
        at += 1;
    }
    let from: u8 = kani::any();
    let from = usize::from(from);
    let read = u32::from_le_bytes([bytes[from % 9], bytes[(from + 1) % 9], bytes[(from + 2) % 9], 0]);
    assert_eq!(pixel(&row, from as u32, Run { size: 3, step: Step(3) }), read);
}
