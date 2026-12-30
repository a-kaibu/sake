//! ダイアログの単位の証明 (docs/proofs.tsv)。

use sake_num::{Ratio, mul_div};

use super::{Base, Units, centered, to_pixels};

/// 単位から画素へは、横の二つを横の単位、縦の二つを縦の単位で別々に MulDiv する。
#[kani::proof]
#[kani::unwind(5)]
fn user_dialog_units_to_pixels() {
    let units: [i32; 4] = [i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>()), i32::from(kani::any::<i16>())];
    let across = i32::from(kani::any::<u8>());
    let down = i32::from(kani::any::<u8>());
    let [x, y, cx, cy] = units;
    let got = to_pixels(Units { x, y, cx, cy }, Base { across, down });
    for side in 0..4 {
        let (scale, base) = if side % 2 == 0 { (across, 4) } else { (down, 8) };
        assert_eq!(got[side], mul_div(units[side], Ratio { num: scale, den: base }));
    }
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
    let Some(left) = centered(low..high, size) else { panic!("収まる箱の左端は 32 ビットに収まる") };
    let before = left - low;
    let after = high - (left + size);
    assert!(after - before == 0 || after - before == 1);
}

/// 見せるダイアログの旗は、前面なら記録の無い 0x40000000 が付くだけ違う。
#[kani::proof]
fn user_dialog_shown_flags() {
    assert_eq!(super::show::shown_flags(true), 0x1000_1857);
    assert_eq!(super::show::shown_flags(false), super::show::shown_flags(true) | 0x4000_0000);
}
