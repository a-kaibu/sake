//! システムのフォントの純な関数の証明。

use super::ppem;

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

/// 任意の値と大きさと em の単位で、[`super::scaled`] が (値 × 大きさ + em / 2) / em の切り捨てで、0 の em は断ること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_scaled() {
    let units: u16 = kani::any();
    let ppem: u16 = kani::any();
    let upm: u16 = kani::any();
    let got = super::scaled(u32::from(units), u32::from(ppem), upm);
    if upm == 0 {
        assert_eq!(got, None);
    } else {
        let value = got.unwrap();
        let upm = i64::from(upm);
        let exact = i64::from(units) * i64::from(ppem) + upm / 2;
        assert!(i64::from(value) * upm <= exact);
        assert!(exact < (i64::from(value) + 1) * upm);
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
    } else {
        assert_eq!(got, None);
    }
}

/// 任意の文字の範囲で、最初が 0 で最後が 0xFF 以上のときだけ 0・0xFF・1・2 を答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_chars() {
    let range = super::CharRange { first: kani::any(), last: kani::any() };
    let got = super::chars(range);
    if range.first == 0 && range.last >= 0xFF {
        assert_eq!(got, Some([0, 0xFF, 1, 2]));
    } else {
        assert_eq!(got, None);
    }
}
