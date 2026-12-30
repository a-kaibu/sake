//! 初期化の関数の、種類の見分けの、全ての値についての性質。答えと最後のエラーの Windows 実機との照合は guest/coinit.c と
//! guest/winrtinit.c の縦断試験。

use super::super::Apartment;
use super::{apartment_of, runtime_apartment};

/// 測った旗だけを種類にし、COINIT_APARTMENTTHREADED の印のあるときだけ一本。
#[kani::proof]
#[kani::unwind(1)]
fn apartment_rules() {
    let flags: u32 = kani::any();
    match apartment_of(flags) {
        Some(Apartment::Single) => assert!(flags & 2 != 0 && flags & !6 == 0),
        Some(Apartment::Multi) => assert_eq!(flags, 0),
        None => assert!(flags != 0 && flags != 2 && flags != 6),
    }
}

/// 0 だけが一本、1 だけが複数で、他は断る。
#[kani::proof]
#[kani::unwind(1)]
fn runtime_kinds() {
    let kind: u32 = kani::any();
    match runtime_apartment(kind) {
        Some(Apartment::Single) => assert_eq!(kind, 0),
        Some(Apartment::Multi) => assert_eq!(kind, 1),
        None => assert!(kind > 1),
    }
}
