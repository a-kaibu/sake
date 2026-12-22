//! 書体の寸法 (`Cells::of`) の、表の全ての値についての性質。

use super::{Cells, Measured, USE_TYPO};

/// 寸法は表の値の全てで決まり、間の計算は 32 ビットからあふれない: 同じ規則を 64 ビットで計算した答えと同じ。
#[kani::proof]
#[kani::unwind(4)]
fn gdiplus_font_cells() {
    let measured = Measured { em: kani::any(), selection: kani::any(), win_ascent: kani::any(), win_descent: kani::any(), typo: kani::any(), mac: kani::any() };
    let Some(cells) = Cells::of(measured) else {
        assert!(measured.em == 0);
        return;
    };
    assert!(measured.em != 0 && cells.em == measured.em);
    fn wide(value: impl Into<i64>) -> i64 {
        value.into()
    }
    let modulus = 0x1_0000;
    if measured.selection & USE_TYPO != 0 {
        let (above, below) = (wide(measured.typo[0].max(0)), (-wide(measured.typo[1])).max(0));
        assert!(wide(cells.ascent) == above && wide(cells.descent) == below);
        assert!((above + below + wide(measured.typo[2]) - wide(cells.line)) % modulus == 0);
        return;
    }
    let used = wide(cells.ascent) + wide(cells.descent);
    let tall = wide(measured.mac[0].cast_unsigned()) + wide(measured.mac[1]).abs() + wide(measured.mac[2]);
    let line = if tall <= used { used } else if tall - used > 0x7fff { used + 0x7fff } else { tall };
    assert!((line - wide(cells.line)) % modulus == 0);
    if measured.win_ascent != 0 || measured.win_descent != 0 {
        assert!(cells.ascent == measured.win_ascent && wide(cells.descent) == wide(measured.win_descent.cast_signed()).abs());
    } else {
        assert!(cells.ascent == measured.mac[0].cast_unsigned() && wide(cells.descent) == wide(measured.mac[1]).abs());
    }
}
