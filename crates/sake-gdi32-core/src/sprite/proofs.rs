//! 絵を地に重ねる計算の Kani の検証。

use super::{Heights, Layers, column, component, faded, over, stretched};

/// 任意の成分と不透明度: 足す分は、地 × (255 - 不透明度) を 255 で割った最も近い数。四つの成分は互いに混ざらない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_sprite_over() {
    let (source, ground, alpha): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    let share = (u32::from(ground) * (255 - u32::from(alpha)) + 127) / 255;
    assert_eq!(u32::from(component(source, ground, alpha)), (u32::from(source) + share).min(255));
    let (pixel, under): ([u8; 4], [u8; 4]) = (kani::any(), kani::any());
    let mixed = over(Layers { source: u32::from_le_bytes(pixel), ground: u32::from_le_bytes(under) }).to_le_bytes();
    let part: usize = kani::any();
    kani::assume(part < 4);
    assert_eq!(mixed[part], component(pixel[part], under[part], pixel[3]));
}

/// 縁が 21 と 20 の絵を任意の幅に描く: 列は絵の中で、右へ戻らず、縁より広ければ両端の縁がそのまま出る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_sliced_columns() {
    let (width, x): (u16, u16) = (kani::any(), kani::any());
    let (width, x) = (i64::from(width), i64::from(x));
    let drawn = |x: i64| column((21, 20), width, x);
    let Some(at) = drawn(x) else {
        assert!(x >= width);
        return;
    };
    assert!(x < width && (0..42).contains(&at) && drawn(-1).is_none());
    assert!(drawn(x + 1).is_none_or(|next| next >= at));
    if width >= 41 {
        assert_eq!(at, if x < 21 { x } else if x >= width - 20 { x + 42 - width } else { 21 });
    } else {
        assert!(at != 21);
    }
}

/// 任意の画素と割合: 成分ごとの掛けた値の最も近い数で、255 ならそのまま、0 なら何も無い。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_faded_pixels() {
    let (pixel, share): ([u8; 4], u8) = (kani::any(), kani::any());
    let source = u32::from_le_bytes(pixel);
    let part: usize = kani::any();
    kani::assume(part < 4);
    assert_eq!(u32::from(faded(source, share).to_le_bytes()[part]), (u32::from(pixel[part]) * u32::from(share) + 127) / 255);
    assert!(faded(source, 255) == source && faded(source, 0) == 0);
}

/// 伸び縮みさせた行は、描く高さの中なら絵の中にある。
#[kani::proof]
fn gdi_stretched_rows() {
    let (from, to, y): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    let heights = Heights { from: i64::from(from), to: i64::from(to) };
    match stretched(i64::from(y), heights) {
        Some(row) => assert!(y < to && (from == 0 || (0..heights.from).contains(&row))),
        None => assert!(y >= to),
    }
}
