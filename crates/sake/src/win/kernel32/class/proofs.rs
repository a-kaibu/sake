//! 優先度の種類の決まりの証明。Windows 実機との照合は guest/procthr.c の縦断試験。

use super::{BACKGROUND_BEGIN, BACKGROUND_END, Class};
use crate::win::error::WinError;
use crate::win::kernel32::settings::Settings;

/// 全ての 32 ビットの値で、答えは含むビットの種類のうち最も低いもので、含まなければ無い。種類のビットは一つずつで重ならない。
#[kani::proof]
#[kani::unwind(8)]
fn priority_classes() {
    let bits: u32 = kani::any();
    let found = Class::of(bits);
    let mut seen = 0;
    let mut first = None;
    let mut below = 0;
    for class in Class::ALL {
        assert!(class.bit().count_ones() == 1 && seen & class.bit() == 0);
        assert!(class.base() > below);
        (seen, below) = (seen | class.bit(), class.base());
        if first.is_none() && bits & class.bit() != 0 {
            first = Some(class);
        }
    }
    assert!(found == first);
    assert!(found.is_none() == (bits & seen == 0));
}

/// 全ての値の二つの要求で、背景の処理は始まりと終わりだけで入れ替わり、断った要求は何も変えない。
#[kani::proof]
#[kani::unwind(8)]
fn background_modes() {
    let mut settings = Settings::START;
    for _ in 0..2 {
        let before = settings;
        let asked: u32 = kani::any();
        match settings.classify(asked, kani::any()) {
            Ok(()) if asked == BACKGROUND_BEGIN => assert!(!before.background && settings.background && settings.class == Class::Normal),
            Ok(()) if asked == BACKGROUND_END => assert!(before.background && !settings.background && settings.class == before.class),
            Ok(()) => assert!(settings.background == before.background && Class::of(asked).is_some()),
            Err(error) => {
                assert!(settings == before);
                assert!((error == WinError::INVALID_PARAMETER) == (asked != BACKGROUND_BEGIN && asked != BACKGROUND_END));
            }
        }
    }
}
