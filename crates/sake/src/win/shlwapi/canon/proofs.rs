//! PathCanonicalizeW の根と部分の見分け (`is_root`・`part_of`・`letter`) の性質。畳み方の Windows 実機との照合は
//! guest/pathcanon.c・guest/pathcanon5.c の縦断試験 (五つの字の長さ 5 までの全ての並び)。

use super::{BACKSLASH, COLON, DOT, Part, is_root, letter, part_of};

/// 根は `\` で終わる三単位までの三つの形だけで、`.` と `..` の部分は根でも名前でもない。
#[kani::proof]
#[kani::unwind(5)]
fn canon_roots() {
    let units: [u16; 4] = kani::any();
    let len: usize = kani::any_where(|&len| len <= 4);
    let text = &units[..len];
    if is_root(text) {
        assert!((1..=3).contains(&len) && text[len - 1] == BACKSLASH);
        assert!(len != 2 || text[0] == BACKSLASH);
        assert!(len != 3 || (letter(text[0]) && text[1] == COLON));
        assert_eq!(part_of(text), Part::Name);
    }
    match part_of(text) {
        Part::Here => assert!(len == 1 && text[0] == DOT),
        Part::Up => assert!(len == 2 && text[0] == DOT && text[1] == DOT),
        Part::Name => assert!(len == 0 || len > 2 || text[0] != DOT || (len == 2 && text[1] != DOT)),
    }
}
