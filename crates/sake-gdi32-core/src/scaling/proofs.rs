//! em の単位の値を画素にする計算の証明。

use super::{Em, Glyph, Rows, Span, WinLine, across, bolder, emboldened, shrunk};

/// 任意の 16 ビットの値と 8 ビットの大きさで、TrueType の em の単位 (0・256・1000・1024・2048) の各々について
/// [`Em::unsigned`] が (値 × 大きさ + em / 2) / em の切り捨てで、0 の em は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_scaled() {
    const UNITS_PER_EM: [u16; 5] = [0, 256, 1000, 1024, 2048];
    let units: u16 = kani::any();
    let ppem: u8 = kani::any();
    let which: usize = kani::any();
    kani::assume(which < UNITS_PER_EM.len());
    let upm = UNITS_PER_EM[which];
    let got = Em { ppem: u32::from(ppem), upm }.unsigned(u32::from(units));
    if upm == 0 {
        assert_eq!(got, None);
    } else {
        let value = u64::from(got.unwrap().unsigned_abs());
        let upm = u64::from(upm);
        let exact = u64::from(units) * u64::from(ppem) + upm / 2;
        assert!(value * upm <= exact);
        assert!(exact < (value + 1) * upm);
    }
}

/// 任意の符号付き 16 ビットの値と 8 ビットの大きさで、TrueType の em の単位 (0・256・1000・1024・2048) の各々について
/// [`Em::signed`] が (値 × 大きさ) / em に最も近い画素 (半分は 0 から遠い方) で、0 の em は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_outline_scaled() {
    const UNITS_PER_EM: [u16; 5] = [0, 256, 1000, 1024, 2048];
    let units: i16 = kani::any();
    let ppem: u8 = kani::any();
    let which: usize = kani::any();
    kani::assume(which < UNITS_PER_EM.len());
    let upm = UNITS_PER_EM[which];
    let got = Em { ppem: u32::from(ppem), upm }.signed(i32::from(units));
    if upm == 0 {
        assert_eq!(got, None);
    } else {
        let value = i64::from(got.unwrap());
        let upm = i64::from(upm);
        let exact = i64::from(units) * i64::from(ppem) * 2;
        let apart = (2 * value * upm - exact) * i64::from(units.signum());
        assert!(-upm < apart && apart <= upm);
    }
}

/// 任意の幅と縦の大きさで、MS ゴシックの平均の幅 (em の単位 256 の 128) では幅 0 が縦と同じ、正の幅がその 2 倍で、負の幅は断ること。
/// 平均の幅が 0 か負でも断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_across() {
    let (width, y): (i32, u32) = (i32::from(kani::any::<i16>()), kani::any());
    let got = across(width, y, 128, 256);
    if width < 0 {
        assert_eq!(got, None);
    } else if width == 0 {
        assert_eq!(got, Some(y));
    } else {
        assert_eq!(got, Some(width.unsigned_abs() * 2));
    }
    let average: i16 = kani::any();
    if width > 0 && average <= 0 {
        assert_eq!(across(width, y, average, 256), None);
    }
}

/// 任意の 8 ビットの大きさと em の 1/2 と 1/4 で、em を割った単位の画素であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_em_portion() {
    let ppem: u8 = kani::any();
    let em = Em { ppem: u32::from(ppem), upm: 256 };
    let divisor: u16 = kani::any();
    assert_eq!(em.portion(divisor), if divisor == 0 { None } else { em.signed(i32::from(256 / divisor)) });
}

/// 全角でなければ二つの幅が同じで、全角なら 2 倍の方が平均の幅の画素の 2 倍であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_em_widened() {
    let (units, average): (u8, u8) = (kani::any(), kani::any());
    let fixed: bool = kani::any();
    let em = Em { ppem: 16, upm: 256 };
    let found = em.widened(Glyph { units: u32::from(units), average: i32::from(average), fixed }).unwrap();
    assert_eq!(Some(found.plain), em.unsigned(u32::from(units)));
    if fixed && u32::from(average) * 2 == u32::from(units) {
        assert_eq!(Some(found.twice), em.unsigned(u32::from(average)).map(|half| half * 2));
    } else {
        assert_eq!(found.twice, found.plain);
    }
}

/// 任意の上と下で、収まるときだけ和を答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_rows_height() {
    let (ascent, descent): (i32, i32) = (kani::any(), kani::any());
    let sum = i64::from(ascent) + i64::from(descent);
    assert_eq!(Rows { ascent, descent }.height().map(i64::from), i32::try_from(sum).ok().map(i64::from));
}

/// 任意の下で、下端は符号を変えた値であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_rows_bottom() {
    let descent: i32 = kani::any();
    assert_eq!(Rows { ascent: 0, descent }.bottom(), -i64::from(descent));
}

/// 任意の 8 ビットの上と行で、行が上より小さいときだけ断り、他は上と下の差を画素にすること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_win_rows() {
    let (ascent, line): (u8, u8) = (kani::any(), kani::any());
    let em = Em { ppem: 16, upm: 256 };
    let found = WinLine { ascent: u32::from(ascent), line: u32::from(line) }.rows(em);
    assert_eq!(found.is_some(), line >= ascent);
    if let Some(rows) = found {
        assert_eq!(Some(rows.descent), em.unsigned(u32::from(line - ascent)));
        assert_eq!(Some(rows.ascent), em.unsigned(u32::from(ascent)));
    }
}

/// 任意の幅で、太字の合成で幅があるときだけ 1 広いこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_emboldened() {
    let width: i32 = kani::any();
    let bold: bool = kani::any();
    let wanted = i64::from(width) + i64::from(bold && width != 0);
    assert_eq!(emboldened(width, bold).map(i64::from), i32::try_from(wanted).ok().map(i64::from));
}

/// 任意の上と下と em で、収まるときだけ高さと em の差を答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_rows_leading() {
    let (ascent, descent, ppem): (i16, i16, i32) = (kani::any(), kani::any(), kani::any());
    let rows = Rows { ascent: i32::from(ascent), descent: i32::from(descent) };
    let wanted = i64::from(ascent) + i64::from(descent) - i64::from(ppem);
    assert_eq!(rows.leading(ppem).map(i64::from), i32::try_from(wanted).ok().map(i64::from));
}

/// 任意の幅で、太字なら 1 広いこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_bolder() {
    let (width, bold): (i32, bool) = (kani::any(), kani::any());
    assert_eq!(bolder(width, bold), width.saturating_add(i32::from(bold)));
}

/// 任意の大きさで、縮めた大きさは元の大きさ以下であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_shrunk() {
    let ppem: u8 = kani::any();
    if let Some((_, smaller)) = shrunk(u32::from(ppem)) {
        assert!(smaller <= u32::from(ppem));
    }
}

/// 任意の箱と送り幅で、左か右へ出るときだけはみ出すこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_span_overhangs() {
    let (left, width, advance): (i16, i16, i16) = (kani::any(), kani::any(), kani::any());
    let found = Span { left: i32::from(left), width: i32::from(width) }.overhangs(i32::from(advance));
    assert_eq!(found, Some(left < 0 || i32::from(left) + i32::from(width) > i32::from(advance)));
}
