//! 字の形の純な関数の証明。

use super::{Shade, clamped, covered, is_measured, packed, pixels, smear};

/// 任意の形。
fn shade() -> Shade {
    match kani::any::<u8>() & 3 {
        0 => Shade::Bit,
        1 => Shade::Of4,
        2 => Shade::Of16,
        _ => Shade::Of64,
    }
}

/// 任意の大きさと em の単位で、確かめた大きさは 64 倍が em の単位で割り切れる 18 から 64 画素 (GGO_BITMAP は 23 から) だけで、em の単位が 0 なら無いこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_sizes() {
    let (shade, ppem, upm) = (shade(), kani::any::<u32>(), kani::any::<u16>());
    let got = is_measured(shade, ppem, upm);
    let least = if shade == Shade::Bit { 23 } else { 18 };
    if ppem < least || ppem > 64 || upm == 0 {
        assert!(!got);
    } else {
        assert_eq!(got, ppem * 64 % u32::from(upm) == 0);
    }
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

/// 任意の 32 ビットの標本の範囲と 1・2・4・8 の標本の数で、画素の範囲が標本の範囲を含む最も狭いものであること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_form_pixels() {
    let (start, end) = (i64::from(kani::any::<i32>()), i64::from(kani::any::<i32>()));
    let samples = shade().samples();
    let (left, right) = pixels((start, end), samples);
    assert!(left * samples <= start && start < (left + 1) * samples);
    assert!((right - 1) * samples < end && end <= right * samples);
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
