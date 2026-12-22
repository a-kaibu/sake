//! DuplicateHandle の旗 (`options_of`) の性質。写したハンドルと Windows 実機との照合は guest/dupself.c の縦断試験。

use super::{Asked, options_of};

/// 受け取る旗は 0 から 3 までの四つだけで、二つのビットがそれぞれの求めること。
#[kani::proof]
#[kani::unwind(1)]
fn duplicate_options() {
    let options: u32 = kani::any();
    let expected = if options < 4 { Some(Asked { close: options % 2 == 1, same: options >= 2 }) } else { None };
    assert_eq!(options_of(options), expected);
}

/// 継ぐハンドルだけが最下位のビットを立て、他のビット (閉じるのを防ぐ旗など) は立てない。
#[kani::proof]
#[kani::unwind(1)]
fn handle_information_flags() {
    let inherited: bool = kani::any();
    let flags = super::information(inherited);
    assert_eq!(flags & 1 == 1, inherited);
    assert_eq!(flags & !1, 0);
}
