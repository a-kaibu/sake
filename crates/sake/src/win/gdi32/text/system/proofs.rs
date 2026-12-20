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
