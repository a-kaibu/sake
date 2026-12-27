//! 通知のフィルタの分け方と、置き換えたファイルの変化の性質。Windows との照合は guest/chgnotif.c・guest/chgkinds.c の縦断試験。

use crate::notify::Filter;
use crate::notify::UNMEASURED;
use crate::notify::filter_of;
use sake::win::kernel32::notify::name_kind;
use sake::svc::watches::Kinds;
use sake::win::kernel32::look::Kind;

/// フィルタは、FILE_NOTIFY_CHANGE_* でないビットか空なら不正、測っていない種類を含めば測っていない、他はその組。
#[kani::proof]
#[kani::unwind(1)]
fn change_filter() {
    let bits: u32 = kani::any();
    let known = UNMEASURED | 0x1F;
    match filter_of(bits) {
        Filter::Invalid => assert!(bits == 0 || bits & !known != 0),
        Filter::Unmeasured => assert!(bits & !known == 0 && bits & UNMEASURED != 0),
        Filter::Kinds(kinds) => {
            assert!(bits != 0 && bits & !0x1F == 0);
            assert_eq!(Some(kinds), Kinds::of_filter(bits));
        }
    }
    assert!(!name_kind(Kind::File).meets(name_kind(Kind::Directory)));
}
