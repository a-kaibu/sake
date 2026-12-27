//! システムのフォントの純な関数の証明。

use super::{Choice, across, doubles, ppem};
use sake::run::CodePage;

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
    let panose = super::Panose { family: kani::any(), serif: kani::any(), proportion: kani::any() };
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

/// 任意のコードページ。
fn any_code_page() -> CodePage {
    code_page(kani::any())
}

/// ダイアログの文字集合が、932 なら 0x80、1252 なら 0 であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dialog_charset() {
    let page = any_code_page();
    assert_eq!(super::dialog_charset(page), if matches!(page, CodePage::Japanese) { 0x80 } else { 0 });
}

/// 任意の文字集合で、0 と 0x80 はそのまま、1 は 932 なら 0x80、1252 なら 0 になり、他は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_charset() {
    let asked: u8 = kani::any();
    let page = any_code_page();
    let ansi = if matches!(page, CodePage::Japanese) { 0x80 } else { 0 };
    let want = if asked == 0 || asked == 0x80 { Some(asked) } else if asked == 1 { Some(ansi) } else { None };
    assert_eq!(super::charset(asked, page), want);
}

/// 任意の文字の範囲とコードページで、最後が 0xFF 以上のとき、最初が 0 なら 0・0xFF・既定の文字 (932 は 0xA5、1252 は 1)・2、1252 で 13 なら 11・0xFF・12・13、1252 で 0x20 なら 0x1E・0xFF・0x1F・0x20 を答え、他は答えないこと。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_system_chars() {
    let range = crate::text::sysface::CharRange { first: kani::any(), last: kani::any() };
    let page = any_code_page();
    let got = super::chars::chars(range, page);
    let japanese = matches!(page, CodePage::Japanese);
    let want = match range.first {
        0 => Some([0, 0xFF, if japanese { 0xA5 } else { 1 }, 2]),
        13 if !japanese => Some([11, 0xFF, 12, 13]),
        0x20 if !japanese => Some([0x1E, 0xFF, 0x1F, 0x20]),
        _ => None,
    };
    assert_eq!(got, want.filter(|_| range.last >= 0xFF));
}

/// 任意の文字の範囲と文字集合で、ANSI_CHARSET か SHIFTJIS_CHARSET で最初が 0 か 0x20 のときだけ (最初, 最後, コードページの既定の文字, 区切り) を答えること。
#[kani::proof]
#[kani::unwind(9)]
fn gdi_system_wide_chars() {
    let range = crate::text::sysface::CharRange { first: kani::any(), last: kani::any() };
    let charset: u8 = kani::any();
    let code_page = code_page(kani::any());
    let got = super::wide_chars(range, charset, code_page);
    match (charset, range.first, code_page) {
        (0 | 0x80, 0, CodePage::Japanese) => assert_eq!(got, Some([0, range.last, 0xFF65, 2])),
        (0 | 0x80, 0, CodePage::Western) => assert_eq!(got, Some([0, range.last, 1, 2])),
        (0 | 0x80, 0x20, CodePage::Japanese) => assert_eq!(got, Some([0x20, range.last, 0xFF65, 0x20])),
        (0 | 0x80, 0x20, CodePage::Western) => assert_eq!(got, Some([0x20, range.last, 0x1F, 0x20])),
        (0 | 0x80, 13, CodePage::Western) => assert_eq!(got, Some([13, range.last, 12, 13])),
        _ => assert_eq!(got, None),
    }
}

/// 任意の大きさで、比例し始める大きさより小さいときだけ像か命令の幅であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_hinted() {
    let (ppem, linear): (u32, u8) = kani::any();
    assert_eq!(super::hinted(ppem, linear), u32::from(linear) > ppem);
}

/// 任意の太さで、550 までは面のまま、600 からは太字を合成し、間は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_bold() {
    let weight: u32 = kani::any();
    let want = if weight <= 550 { Some(false) } else if weight >= 600 { Some(true) } else { None };
    assert_eq!(super::bold(weight), want);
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
    assert_eq!(super::japanese::is_japanese_size(ppem, bold), measured.contains(&(ppem, bold)));
    kani::cover!(bold && ppem == 16);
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

/// 任意の訳とコードページと幅で、テンプレートの形で、932 の DLGTEMPLATEEX の名前そのものの面だけが可変の 0x32 か等幅の 0x31、他は 0 であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dialog_pitch() {
    let choice = match kani::any::<u8>() % 4 {
        0 => Choice::Named,
        1 => Choice::Substituted,
        2 => Choice::Shell,
        _ => Choice::Mapped,
    };
    let page = any_code_page();
    let fixed: bool = kani::any();
    let extended: bool = kani::any();
    let named = extended && choice == Choice::Named && matches!(page, CodePage::Japanese);
    let want = if !named { 0 } else if fixed { 0x31 } else { 0x32 };
    assert_eq!(super::dialog_pitch(choice, page, extended, fixed), want);
}

/// 任意の 32 ビットの文字の引数と文字集合で、上の 16 ビットは答えを変えず、SHIFTJIS_CHARSET の先のバイトを持つ値だけが
/// 2 バイトの字 (後のバイトが 0 なら `Cut`) で、他は下のバイトだけの 1 バイトの字であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_spelled() {
    use super::Spelled;
    let ch: u32 = kani::any();
    let charset: u8 = kani::any();
    let got = Spelled::of(ch, charset);
    let high = (ch >> 8) & 0xFF;
    let low = ch & 0xFF;
    let leads = charset == 0x80 && (0x81..=0x9F).contains(&high) | (0xE0..=0xFC).contains(&high);
    match got {
        Spelled::One(byte) => assert!(!leads && u32::from(byte) == low),
        Spelled::Pair([first, second]) => assert!(leads && low != 0 && u32::from(first) == high && u32::from(second) == low),
        Spelled::Cut => assert!(leads && low == 0),
    }
}

/// 任意の 32 ビットの文字で、既定の文字のグリフで描くのは、空白のグリフを持つ字を除く制御文字と、私用領域の 4 字だけであること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_undrawn() {
    let code: u32 = kani::any();
    let control = code < 0x20 || (0x7F..0xA0).contains(&code);
    let blank = code == 0 || code == 2 || code == 0xC || code == 0xD || code == 0x7F;
    let private = code.wrapping_sub(0xF8F0) < 4;
    assert_eq!(super::is_undefined(code), (control && !blank) || private);
}

/// 任意の大きさと太さの組と任意の 32 ビットの文字で、0x20 から 0x7E だけに 1 以上の幅があり、他は `None` であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_shell_letter() {
    let (row, bold): (usize, bool) = kani::any();
    kani::assume(row < super::shell::SHELL_FONTS.len());
    let code: u32 = kani::any();
    let width = super::shell::SHELL_FONTS[row][usize::from(bold)].letter(code);
    assert_eq!(width.is_some(), (0x20..=0x7E).contains(&code));
    assert!(width.is_none_or(|width| width > 0));
}

/// 実機で測った四つは、どのコードページでもそのまま答え、測っていない TEXTMETRICW は拒む。範囲は [`super::chars`] と [`super::wide_chars`] のまま。
#[kani::proof]
#[kani::unwind(9)]
fn gdi_chars_of_a_measured_face() {
    let code_page = any_code_page();
    let (measured, charset): ([u8; 4], u8) = kani::any();
    assert!(super::Chars::Measured(measured).ansi(code_page) == Some(measured));
    assert!(super::Chars::Measured(measured).wide(charset, code_page).is_none());
    let range = crate::text::sysface::CharRange { first: kani::any(), last: kani::any() };
    assert!(super::Chars::Range(range).ansi(code_page) == super::chars::chars(range, code_page));
    assert!(super::Chars::Range(range).wide(charset, code_page) == super::wide_chars(range, charset, code_page));
}
