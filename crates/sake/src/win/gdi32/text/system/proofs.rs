//! システムのフォントの純な関数の証明。

use super::{Choice, ppem};
use crate::run::CodePage;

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

/// 任意の PANOSE と等幅の印で、(2, 11) だけが答え (等幅 0x36・可変 0x27) を持つこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_pitch_and_family() {
    let panose = super::Panose { family: kani::any(), serif: kani::any() };
    let fixed: bool = kani::any();
    let got = super::pitch_and_family(panose, fixed);
    if panose.family == 2 && panose.serif == 11 {
        assert_eq!(got, Some(if fixed { 0x36 } else { 0x27 }));
    } else if panose.family == 2 && panose.serif == 0 && fixed {
        assert_eq!(got, Some(0x06));
    } else {
        assert_eq!(got, None);
    }
}

/// 任意のコードページ。
fn any_code_page() -> CodePage {
    if kani::any() { CodePage::Japanese } else { CodePage::Western }
}

/// ダイアログの文字集合が、932 なら 0x80、1252 なら 0 であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dialog_charset() {
    let page = any_code_page();
    assert_eq!(super::dialog_charset(page), if matches!(page, CodePage::Japanese) { 0x80 } else { 0 });
}

/// 任意の文字集合で、0 と 0x80 はそのまま、932 の 1 だけが 0x80 になり、他は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_charset() {
    let asked: u8 = kani::any();
    let page = any_code_page();
    let want = if asked == 0 || asked == 0x80 { Some(asked) } else if asked == 1 && matches!(page, CodePage::Japanese) { Some(0x80) } else { None };
    assert_eq!(super::charset(asked, page), want);
}

/// 任意の形の値で、932 の族 0x20 だけが 0x30 になり、下の 4 ビットは変わらないこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_pitch_on() {
    let shape: u8 = kani::any();
    let page = any_code_page();
    let got = super::pitch_on(shape, page);
    assert_eq!(got & 0x0F, shape & 0x0F);
    let family = if matches!(page, CodePage::Japanese) && shape >> 4 == 2 { 3 } else { shape >> 4 };
    assert_eq!(got >> 4, family);
}

/// 任意の文字の範囲とコードページで、最初が 0 で最後が 0xFF 以上のときだけ 0・0xFF・既定の文字 (932 は 0xA5、1252 は 1)・2 を答えること。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_system_chars() {
    let range = super::CharRange { first: kani::any(), last: kani::any() };
    let page = any_code_page();
    let got = super::chars(range, page);
    if range.first == 0 && range.last >= 0xFF {
        assert_eq!(got, Some([0, 0xFF, if matches!(page, CodePage::Japanese) { 0xA5 } else { 1 }, 2]));
    } else {
        assert_eq!(got, None);
    }
}

/// 任意の文字の範囲と文字集合で、SHIFTJIS_CHARSET と最初が 0 か 0x20 のときだけ (最初, 最後, 0xFF65, 区切り) を答えること。
#[kani::proof]
#[kani::unwind(9)]
fn gdi_system_wide_chars() {
    let range = super::CharRange { first: kani::any(), last: kani::any() };
    let charset: u8 = kani::any();
    let got = super::wide_chars(range, charset);
    match (charset, range.first) {
        (0x80, 0) => assert_eq!(got, Some([0, range.last, 0xFF65, 2])),
        (0x80, 0x20) => assert_eq!(got, Some([0x20, range.last, 0xFF65, 0x20])),
        _ => assert_eq!(got, None),
    }
}

/// 任意の太さで、550 までは面のまま、600 からは太字を合成し、間は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_bold() {
    let weight: u32 = kani::any();
    let want = if weight <= 550 { Some(false) } else if weight >= 600 { Some(true) } else { None };
    assert_eq!(super::bold(weight), want);
}

/// 任意の訳とコードページと幅で、テンプレートの形で、932 の DLGTEMPLATEEX の名前そのものの面だけが可変の 0x32 か等幅の 0x31、他は 0 であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dialog_pitch() {
    let choice = match kani::any::<u8>() % 3 {
        0 => Choice::Named,
        1 => Choice::Substituted,
        _ => Choice::Mapped,
    };
    let page = any_code_page();
    let fixed: bool = kani::any();
    let extended: bool = kani::any();
    let named = extended && choice == Choice::Named && matches!(page, CodePage::Japanese);
    let want = if !named { 0 } else if fixed { 0x31 } else { 0x32 };
    assert_eq!(super::dialog_pitch(choice, page, extended, fixed), want);
}
