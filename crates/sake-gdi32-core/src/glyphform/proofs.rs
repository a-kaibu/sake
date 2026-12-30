//! 字の形の純な関数の証明。

use super::{Ppem, Shade, clamped, covered, is_gray_measured, is_measured, packed, sampled, smear};
use super::Smoothing;

/// 任意の形。
fn shade() -> Shade {
    match kani::any::<u8>() & 3 {
        0 => Shade::Bit,
        1 => Shade::Of4,
        2 => Shade::Of16,
        _ => Shade::Of64,
    }
}

/// 任意の横と縦の大きさで、濃さの形は縦 7 から 256・横 8 から 256 (縦と同じなら 7 も)、GGO_BITMAP は横と縦が同じ 23 から 64 だけであること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_sizes() {
    let (shade, x, y) = (shade(), kani::any::<u32>(), kani::any::<u32>());
    let got = is_measured(shade, Ppem { wide: x, tall: y });
    let want = if shade == Shade::Bit { x == y && y >= 23 && y <= 64 } else { y >= 7 && y <= 256 && x <= 256 && (x >= 8 || x == y) };
    assert_eq!(got, want);
}

/// 任意の番号で、GGO_BITMAP と三つの濃さの形式だけが形を持ち、濃さの上限が 1 画素の標本の数 (2・4・8 の 2 乗、GGO_BITMAP は 1) であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_shades() {
    let format: u32 = kani::any();
    let got = Shade::of(format);
    assert_eq!(got.is_some(), matches!(format, 1 | 4 | 5 | 6));
    if let Some(shade) = got {
        let samples = shade.samples();
        assert_eq!(i64::from(shade.full()), samples * samples);
        assert_eq!(samples, if format == 1 { 1 } else { 1 << (format - 3) });
    }
}

/// 2^20 までの幅で、行のバイト数が画素の全てを入れる最も少ない DWORD の数の 4 倍であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_stride() {
    let (shade, width) = (shade(), kani::any::<usize>());
    kani::assume(width <= 1 << 20);
    let stride = shade.stride(width);
    let bits = if shade == Shade::Bit { width } else { width * 8 };
    assert_eq!(stride % 4, 0);
    assert!(stride * 8 >= bits);
    assert!(bits == 0 && stride == 0 || stride * 8 < bits + 32);
}

/// 任意の 32 ビットの両端で、範囲は空でなく、真ん中が両端の間にある標本の全てを含み、そういう標本があれば両端の標本がそれであること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_covered() {
    let (low, high) = (i64::from(kani::any::<i32>()), i64::from(kani::any::<i32>()));
    kani::assume(low <= high);
    let (start, end) = covered(low, high);
    let center = |sample: i64| sample * 64 + 32;
    assert!(start < end);
    assert!(center(start) >= low && center(start - 1) < low);
    assert!(center(end) > high);
    assert!(end == start + 1 || center(end - 1) <= high);
}

/// 任意の 32 ビットの空でない二つの範囲で、答えが箱の中の空でない範囲で、箱の中の灯りは変えないこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_clamped() {
    let range = || {
        let (start, end) = (i64::from(kani::any::<i32>()), i64::from(kani::any::<i32>()));
        kani::assume(start < end);
        (start, end)
    };
    let (span, room) = (range(), range());
    let got = clamped(span, room);
    assert!(room.0 <= got.0 && got.0 < got.1 && got.1 <= room.1);
    if span.0 >= room.0 && span.1 <= room.1 {
        assert_eq!(got, span);
    } else if span.0 < room.1 && room.0 < span.1 {
        assert_eq!(got, (span.0.max(room.0), span.1.min(room.1)));
    }
}

/// 任意の濃さの 4 画素で、画素ごとに元の自分と左の和を上限で止めた値になること。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_form_smear() {
    let before: [u8; 4] = kani::any();
    let full = shade().full();
    kani::assume(before[0] <= full && before[1] <= full && before[2] <= full && before[3] <= full);
    let mut line = before;
    smear(&mut line, full);
    let at: usize = kani::any();
    kani::assume(at < 4);
    let left = if at == 0 { 0 } else { before[at - 1] };
    assert_eq!(line[at], (before[at] + left).min(full));
}

/// 任意の濃さの 10 画素で、GGO_BITMAP は左の画素が上の位のビット、他は 1 バイトずつで、行の残りは 0 であること。
#[kani::proof]
#[kani::unwind(13)]
fn gdi_form_packed() {
    let line: [u8; 10] = kani::any();
    let shade = shade();
    let stride = shade.stride(line.len());
    let got = packed(&line, shade, stride);
    assert_eq!(got.len(), stride);
    let at: usize = kani::any();
    if shade == Shade::Bit {
        kani::assume(at < stride * 8);
        let bit = got[at / 8] >> (7 - at % 8) & 1;
        assert_eq!(bit, u8::from(at < line.len() && line[at] != 0));
    } else {
        kani::assume(at < stride);
        assert_eq!(got[at], if at < line.len() { line[at] } else { 0 });
    }
}

/// 任意の 32 ビットの 1/64 画素の座標と四つの形で、標本の座標が端数なく元の座標へ戻り、座標の順と隣の間隔 (標本の数) を保つこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_hinted_units() {
    let (samples, units) = (shade().samples(), i64::from(kani::any::<i32>()));
    let at = sampled(units, samples);
    assert_eq!(at % samples, 0);
    assert_eq!(at / samples, units);
    assert_eq!(sampled(units + 1, samples) - at, samples);
}

/// 任意の大きさと太さと滑らかさの手段で、灰色の命令で描くと確かめたのは横と縦が同じ 9 から 72 画素の、太字でなく手段のあるものだけであること。
#[kani::proof]
fn gdi_form_gray_sizes() {
    let size = Ppem { wide: kani::any(), tall: kani::any() };
    let bold: bool = kani::any();
    let smoothing: Smoothing = kani::any();
    let plain = smoothing == Smoothing::Plain;
    assert_eq!(is_gray_measured(size, bold, smoothing), !bold && !plain && size.wide == size.tall && size.tall >= 9 && size.tall <= 72);
}

/// 任意の形と行の数と長さで、1 行はその形のバイト数、全体は行の数倍であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_shade_need() {
    let (shade, count, width) = (shade(), kani::any::<u8>(), kani::any::<u8>());
    let rows = core::iter::repeat_n(usize::from(width), usize::from(count));
    let (stride, total) = shade.need(rows);
    assert_eq!(stride, shade.stride(if count == 0 { 0 } else { usize::from(width) }));
    assert_eq!(total, stride * usize::from(count));
}
