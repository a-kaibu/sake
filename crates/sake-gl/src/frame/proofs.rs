//! 面の関数の引数と画素の範囲の Kani の証明。

use crate::frame::read::Stretch;
use sake_geom::{Point, Size};
use super::accum::{Channel, Operation};
use super::cells::Cells;
use super::clear::{Buffers, Span};
use super::copy::Copy;
use super::read::Overlap;
use crate::error::GlError;
use crate::format::{Color, Number};

/// glClear は、四つの面のビットだけを受け付け、立っているビットの面だけを消す。
#[kani::proof]
#[kani::unwind(6)]
fn gl_clear_buffers() {
    let bits: u32 = kani::any();
    match Buffers::new(bits) {
        Ok(buffers) => assert!(bits & !0x4700 == 0 && [buffers.depth, buffers.accum, buffers.stencil, buffers.color] == [0x100, 0x200, 0x400, 0x4000].map(|bit| bits & bit != 0)),
        Err(error) => assert!(bits & !0x4700 != 0 && error == GlError::InvalidValue),
    }
}

/// glCopyPixels は、負でない大きさと三つの面だけを、大きさ、面の順の誤りで受け付ける。
#[kani::proof]
#[kani::unwind(4)]
fn gl_copy_args() {
    let (area, source): ([i32; 4], u32) = kani::any();
    let (sized, known) = (area[2] >= 0 && area[3] >= 0, (0x1800..=0x1802).contains(&source));
    let [x, y, width, height] = area;
    match Copy::new(Point { x, y }, Size { width, height }, source) {
        Ok(_) => assert!(sized && known),
        Err(error) => assert!(!(sized && known) && error == if sized { GlError::InvalidEnum } else { GlError::InvalidValue }),
    }
}

/// 累積の成分は、どの演算の後もビット数の範囲に回して収まり、消す値は最も大きい値に届かない。
#[kani::proof]
#[kani::unwind(6)]
fn gl_accum_values() {
    let (word, bits, value, clear): (u32, u8, i32, f32) = kani::any();
    assert!(Operation::new(word).is_some() == (0x100..=0x104).contains(&word));
    kani::assume(bits <= 16);
    let channel = Channel { bits };
    let held = i64::from(channel.wrapped(value));
    let span = 1i64 << bits;
    assert!(-span <= 2 * held && 2 * held < span && (i64::from(value) - held) % span == 0 || bits == 0 && held == 0);
    kani::assume((-1.0..=1.0).contains(&clear) && bits >= 2);
    let cleared = i64::from(channel.cleared(clear));
    assert!(-span < 2 * cleared && 2 * cleared < span - 2);
}

/// 画像の行か列と面の重なりは、どの位置と大きさでも、面と画像の両方の中にあって、同じ所を指す。
#[kani::proof]
#[kani::unwind(1)]
fn gl_overlaps() {
    let (origin, size, limit): (i32, u32, u32) = kani::any();
    let Overlap { window, image, count } = Overlap::new(Stretch { origin, size }, limit);
    if count > 0 {
        assert!(u64::from(window) + u64::from(count) <= u64::from(limit) && u64::from(image) + u64::from(count) <= u64::from(size));
        assert!(i64::from(window) - i64::from(origin) == i64::from(image));
    }
    // 数え漏れが無い: 両方の中にある画素は全て重なりの中。
    let at: u32 = kani::any();
    let inside = i64::from(at) + i64::from(origin);
    if at < size && 0 <= inside && inside < i64::from(limit) {
        assert!(image <= at && u64::from(at) < u64::from(image) + u64::from(count));
    }
}

/// 色の画素の値は、成分に分けて置き直すと、色に使うビットが元に戻る。4 ビットの面では、黒か明るい色になる。
#[kani::proof]
#[kani::unwind(4)]
fn gl_cell_colors() {
    let (raw, number, six): (u32, u32, bool) = kani::any();
    let Some(number) = Number::new(number) else { return };
    let format = number.format();
    let channels = Cells::new(format, six, &[]).channels();
    let again = channels.pack(channels.unpack(raw));
    assert!(again == match (format.color, six) {
        (Color::Bits32 | Color::Bits24, _) => raw & 0x00ff_ffff,
        (Color::Bits16, false) => raw & 0x7fff,
        (Color::Bits16, true) => raw & 0xffff,
        (Color::Bits8, _) => raw & 0xff,
        (Color::Bits4, _) if raw & 8 != 0 && raw & 7 != 0 => raw & 15,
        (Color::Bits4, _) => 0,
    });
}

/// 4 ビットの面のディザの表の列は、範囲の始めからのバイトの数だけ進み、右の画素と次の左の画素で同じになる。
#[kani::proof]
#[kani::unwind(1)]
fn gl_dither_halves() {
    let (left, right, x): (u32, u32, u32) = kani::any();
    kani::assume(left <= x && x < right && right <= 0x8000);
    let span = Span { left, right, shared: true };
    assert!(Span { left, right, shared: false }.column(x) == Some(x));
    let passed = (x >> 1) - (left >> 1);
    match span.column(x) {
        None => assert!(x == left && x & 1 == 0 && x + 1 < right),
        Some(column) => assert!(column == left + passed || column + 1 == left + passed && x & 1 == 0 && x + 1 < right),
    }
    if x & 1 == 1 && x + 2 < right {
        assert!(span.column(x) == span.column(x + 1));
    }
}
