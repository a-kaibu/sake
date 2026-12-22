//! システムのフォントの純な関数の証明。

use super::{across, doubles, ppem};
use crate::run::CodePage;

/// 二つのコードページのどちらか。
const fn code_page(japanese: bool) -> CodePage {
    if japanese { CodePage::Japanese } else { CodePage::Western }
}

/// 任意の高さと行の形で、負の高さはその大きさ、正の高さは行 = em の面でだけその大きさ、0 は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_ppem() {
    let height: i32 = kani::any();
    let line_is_em: bool = kani::any();
    let got = ppem(height, line_is_em);
    if height < 0 {
        assert_eq!(got, Some(height.unsigned_abs()));
    } else if height > 0 && line_is_em {
        assert_eq!(got, Some(height.cast_unsigned()));
    } else {
        assert_eq!(got, None);
    }
}

/// 任意の 16 ビットの値と 8 ビットの大きさで、TrueType の em の単位 (0・256・1000・1024・2048) の各々について
/// [`super::scaled`] が (値 × 大きさ + em / 2) / em の切り捨てで、0 の em は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_scaled() {
    const UNITS_PER_EM: [u16; 5] = [0, 256, 1000, 1024, 2048];
    let units: u16 = kani::any();
    let ppem: u8 = kani::any();
    let which: usize = kani::any();
    kani::assume(which < UNITS_PER_EM.len());
    let upm = UNITS_PER_EM[which];
    let got = super::scaled(u32::from(units), u32::from(ppem), upm);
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

/// 任意の PANOSE と等幅の印で、(2, 11) だけが答え (等幅 0x36・可変は 932 で 0x37、1252 で 0x27) を持つこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_pitch_and_family() {
    let panose = super::Panose { family: kani::any(), serif: kani::any() };
    let fixed: bool = kani::any();
    let japanese: bool = kani::any();
    let got = super::pitch_and_family(panose, fixed, code_page(japanese));
    if panose.family == 2 && panose.serif == 11 {
        assert_eq!(got, Some(if fixed { 0x36 } else if japanese { 0x37 } else { 0x27 }));
    } else if panose.family == 2 && panose.serif == 0 && fixed {
        assert_eq!(got, Some(0x06));
    } else {
        assert_eq!(got, None);
    }
}

/// 任意の文字の範囲で、最初が 0 で最後が 0xFF 以上のときだけ 0・0xFF・(932 は 0xA5、1252 は 1)・2 を答えること。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_system_chars() {
    let range = super::CharRange { first: kani::any(), last: kani::any() };
    let japanese: bool = kani::any();
    let got = super::chars(range, code_page(japanese));
    if range.first == 0 && range.last >= 0xFF {
        assert_eq!(got, Some([0, 0xFF, if japanese { 0xA5 } else { 1 }, 2]));
    } else {
        assert_eq!(got, None);
    }
}

/// 任意の文字の範囲と文字集合で、ANSI_CHARSET か SHIFTJIS_CHARSET で最初が 0 か (932 で) 0x20 のときだけ (最初, 最後, コードページの既定の文字, 区切り) を答えること。
#[kani::proof]
#[kani::unwind(9)]
fn gdi_system_wide_chars() {
    let range = super::CharRange { first: kani::any(), last: kani::any() };
    let charset: u8 = kani::any();
    let code_page = code_page(kani::any());
    let got = super::wide_chars(range, charset, code_page);
    match (charset, range.first, code_page) {
        (0 | 0x80, 0, CodePage::Japanese) => assert_eq!(got, Some([0, range.last, 0xFF65, 2])),
        (0 | 0x80, 0, CodePage::Western) => assert_eq!(got, Some([0, range.last, 1, 2])),
        (0 | 0x80, 0x20, CodePage::Japanese) => assert_eq!(got, Some([0x20, range.last, 0xFF65, 0x20])),
        _ => assert_eq!(got, None),
    }
}

/// 任意の文字と面で、可変の幅の面の半角のカナのときだけ真になること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_hinted() {
    let (code, fixed) = (kani::any(), kani::any());
    let kana = (0xFF61..=0xFF9F).contains(&code);
    assert_eq!(super::hinted(code, fixed), kana && !fixed);
}

/// 任意の太さで、550 までは面のまま、600 からは太字を合成し、間は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_bold() {
    let weight: u32 = kani::any();
    let want = if weight <= 550 { Some(false) } else if weight >= 600 { Some(true) } else { None };
    assert_eq!(super::bold(weight), want);
}

/// 字の命令が決める幅は、表の大きさと文字の組だけにある。
#[kani::proof]
#[kani::unwind(14)]
fn gdi_system_hinted_advance() {
    let (ppem, code): (u32, u32) = kani::any();
    let found = super::hinted_advance(ppem, code);
    let mut listed = None;
    for (size, point, width) in super::HINTED_ADVANCES {
        if size == ppem && point == code {
            listed = Some(width);
        }
    }
    assert_eq!(found, listed);
    kani::cover!(found.is_some());
    kani::cover!(found.is_none());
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

/// CP932 の文字を測ったのは、普通の太さの 11・12・16 と太字の 12・16 だけ。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_system_japanese_sizes() {
    let (ppem, bold): (u32, bool) = kani::any();
    let measured = [(11, false), (12, false), (12, true), (16, false), (16, true)];
    assert_eq!(super::is_japanese_size(ppem, bold), measured.contains(&(ppem, bold)));
    kani::cover!(bold && ppem == 16);
}

/// 任意の頼んだ文字集合とコードページで、0 と 0x80 はそのまま、932 の 1 は 0x80、他は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_charset() {
    let (charset, japanese): (u8, bool) = (kani::any(), kani::any());
    let want = match (charset, japanese) {
        (0, _) => Some(0),
        (0x80, _) | (1, true) => Some(0x80),
        _ => None,
    };
    assert_eq!(super::chosen_charset(charset, code_page(japanese)), want);
}

/// 任意の符号位置で、CP932 に無い字は断り、932 なら 2 バイトの字だけ、1252 なら 2 バイトの字かに関わらず測った四つの範囲の外だけが半角の 2 倍になること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_doubles() {
    let (code, double): (u32, bool) = kani::any();
    assert_eq!(doubles(code, None, code_page(kani::any())), None);
    assert_eq!(doubles(code, Some(double), CodePage::Japanese), Some(double));
    let outside = code > 0x451 && !(code >= 0x2160 && code <= 0x2312) && !(code >= 0x2500 && code <= 0x254B) && code != 0x3000;
    assert_eq!(doubles(code, Some(double), CodePage::Western), Some(outside));
}
