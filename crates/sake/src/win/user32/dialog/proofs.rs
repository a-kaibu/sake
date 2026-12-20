//! ダイアログの規則の証明: MulDiv の丸め、単位から画素、真ん中の置き方、手続きの答えをそのまま返すメッセージ、テンプレートの解釈。

use super::{centered, direct_result, mul_div, to_pixels};

/// MulDiv は正確な商から半分より遠くない (0 で割れば -1)。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_mul_div_rounds() {
    let a: i32 = kani::any();
    let b: i32 = kani::any();
    let c: i32 = kani::any();
    kani::assume(a.unsigned_abs() < 0x1_0000 && b.unsigned_abs() < 0x1_0000);
    let got = mul_div(a, b, c);
    if c == 0 {
        assert_eq!(got, -1);
        return;
    }
    let exact = i64::from(a) * i64::from(b);
    let scaled = i64::from(got) * i64::from(c);
    let gap = (exact - scaled).abs() * 2;
    assert!(gap <= i64::from(c).abs());
}

/// 単位から画素へは、横の二つを横の単位、縦の二つを縦の単位で別々に MulDiv する。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_units_to_pixels() {
    let units: [i32; 4] = [i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>())];
    let across = i32::from(kani::any::<u8>());
    let down = i32::from(kani::any::<u8>());
    let got = to_pixels(units, (across, down));
    assert_eq!(got[0], mul_div(units[0], across, 4));
    assert_eq!(got[1], mul_div(units[1], down, 8));
    assert_eq!(got[2], mul_div(units[2], across, 4));
    assert_eq!(got[3], mul_div(units[3], down, 8));
}

/// 真ん中に置いた箱の左右の余りの差は 0 か 1。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_centered() {
    let low = i32::from(kani::any::<i16>());
    let width = i32::from(kani::any::<u16>());
    let size = i32::from(kani::any::<u16>());
    kani::assume(size <= width);
    let high = low + width;
    let Some(left) = centered(low, high, size) else { panic!("収まる箱の左端は 32 ビットに収まる") };
    let before = left - low;
    let after = high - (left + size);
    assert!(after - before == 0 || after - before == 1);
}

/// 手続きの答えをそのまま返すのは WM_CTLCOLOR* と五つのメッセージだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_dialog_direct_results() {
    let message: u32 = kani::any();
    let colour = 0x0132 <= message && message <= 0x0138;
    let named = message == 0x0039 || message == 0x002E || message == 0x002F || message == 0x0037 || message == 0x0110;
    let expected = colour || named;
    assert_eq!(direct_result(message), expected);
}

/// どんな 16 バイトのテンプレートも解釈は止まらずに答える。
#[kani::proof]
#[kani::unwind(18)]
fn user_dialog_template_never_panics() {
    let bytes: [u8; 16] = kani::any();
    let _ = super::template::parse(&bytes);
}
