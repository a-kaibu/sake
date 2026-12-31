//! テクスチャの画像の Kani の証明: 大きさと段と部分が、いつも決めた範囲に収まる。

use super::{Sides, inside, numbered, span};
use crate::error::GlError;
use crate::texture::level::byte;

/// バイトの値は往復し、範囲の外は端に止まる。
#[kani::proof]
#[kani::unwind(1)]
fn gl_texture_bytes() {
    let (raw, value): (u8, f32) = kani::any();
    assert!(byte(f32::from(raw) / 255.0) == raw);
    kani::assume(value <= 0.0 || value >= 1.0);
    assert!(byte(value) == if value <= 0.0 { 0 } else { 255 });
}

/// 段の番号は 0 から 10 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_texture_levels() {
    let level: i32 = kani::any();
    assert!(numbered(level) == if 0 <= level && level <= 10 { Ok(level as usize) } else { Err(GlError::InvalidValue) });
}

/// 一辺は縁より短くならず、2 の累乗だけを受けるときは 2 の累乗と縁だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_texture_sides() {
    let (side, border): (i32, bool) = kani::any();
    let border = u32::from(border);
    let any: bool = kani::any();
    let answer = inside(side, border, if any { Sides::Any } else { Sides::Powers });
    match answer {
        Ok(inner) => assert!(i64::from(inner) + 2 * i64::from(border) == i64::from(side) && (any || inner & inner.wrapping_sub(1) == 0)),
        Err(error) => assert!(error == GlError::InvalidValue),
    }
}

/// 受けた部分は、縁も数えた辺の中に収まる。
#[kani::proof]
#[kani::unwind(1)]
fn gl_texture_spans() {
    let (from, count, side, border): (i32, i32, u32, u32) = kani::any();
    let (start, end) = (i64::from(from) + i64::from(border), i64::from(from) + i64::from(border) + i64::from(count));
    let fits = 0 <= start && start <= i64::from(u32::MAX) && 0 <= count && end <= i64::from(side);
    assert!(span(from, count, side, border) == if fits { Ok((start as u32, count as u32)) } else { Err(GlError::InvalidValue) });
}
