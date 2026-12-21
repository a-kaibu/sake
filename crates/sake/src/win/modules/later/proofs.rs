//! 後から読み込んだ DLL の数 (`freed`) と、DLL として読むファイルの頭 (`headed`) の性質。Windows 実機との照合は
//! guest/loadpath.c の縦断試験。

use super::{Freed, freed, headed};
use core::num::NonZeroU32;

/// 数は放すたびに一つ減り、1 のときだけ最後になる。
#[kani::proof]
#[kani::unwind(1)]
fn later_library_counts() {
    let loads: NonZeroU32 = kani::any();
    match freed(loads) {
        Freed::Last => assert_eq!(loads.get(), 1),
        Freed::Kept(rest) => assert_eq!(rest.get(), loads.get() - 1),
    }
    if let Some(more) = loads.checked_add(1) {
        assert_eq!(freed(more), Freed::Kept(loads));
    }
}

/// 65 バイトまでの任意の中身は、64 バイトに届き "MZ" で始まるときだけ頭を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn later_library_headed() {
    let bytes: [u8; 65] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 65);
    let file = &bytes[..len];
    assert_eq!(headed(file), len >= 64 && bytes[0] == b'M' && bytes[1] == b'Z');
}
