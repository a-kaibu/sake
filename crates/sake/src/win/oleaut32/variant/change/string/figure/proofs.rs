//! 旗で変わる綴りの性質。Windows 実機との照合は guest/varbstr.c の縦断試験。

use super::super::super::locale::Locale;
use super::{DECIMAL, LEADING, UNKNOWN, asked, bare, point, truth};

/// 引く番号は、元の番号のビットを全て持ち、番号に入らない旗では変わらない。引けない旗が一つでも在れば、小数点も前の 0 も旗の無い時と同じ。
#[kani::proof]
#[kani::unwind(5)]
fn oleaut_figure_flags() {
    let flags: u32 = kani::any();
    let locale = if kani::any() { Locale::English } else { Locale::Japanese };
    for kind in [DECIMAL, LEADING] {
        let found = asked(kind, flags);
        assert_eq!(found.is_none(), flags & UNKNOWN != 0);
        assert!(found.is_none_or(|found| found & kind == kind));
        assert_eq!(found, asked(kind, flags & !0xC0FF_0000));
        assert_eq!(found, asked(kind, flags | u32::from(kind)));
    }
    assert!(point(locale, 0) == '.' && !bare(locale, 0));
    if flags & UNKNOWN != 0 {
        assert!(point(locale, flags) == '.' && !bare(locale, flags));
    }
}

/// 真偽の値の綴りは、下の 16 ビットだけで決まる。
#[kani::proof]
#[kani::unwind(6)]
fn oleaut_truth_spells() {
    let value: u32 = kani::any();
    assert_eq!(truth(value).len(), if value.trailing_zeros() >= 16 { 5 } else { 4 });
}
