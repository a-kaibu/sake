//! RoInitialize の種類の見分け (`apartment_of`) の、全ての値についての性質。答えと最後のエラーの Windows 実機との照合は
//! guest/winrtinit.c の縦断試験。

use super::{Apartment, apartment_of};

/// 0 だけが一本、1 だけが複数で、他は断る。
#[kani::proof]
#[kani::unwind(1)]
fn runtime_kinds() {
    let kind: u32 = kani::any();
    match apartment_of(kind) {
        Some(Apartment::Single) => assert_eq!(kind, 0),
        Some(Apartment::Multi) => assert_eq!(kind, 1),
        None => assert!(kind > 1),
    }
}
