//! 見つからない訳の答えと PROPVARIANT の性質。Windows 実機との照合は guest/wicnames.c と guest/wicnumbers.c。

use sake_image::{Fault, Miss};

use super::{Words, laid, missed, vector};
use crate::refusal::code;

/// 測った訳は失敗の HRESULT で、違う訳は (読めない塊を除いて) 違う答え。測っていない訳だけが答えを持たない。
#[kani::proof]
#[kani::unwind(2)]
fn wic_misses_are_failures() {
    const ALL: [Miss; 12] = [Miss::Slash, Miss::Kind, Miss::Word, Miss::Index, Miss::Far, Miss::Absent, Miss::Argument, Miss::Within, Miss::Star, Miss::Mismatch, Miss::Range, Miss::Unmeasured];
    let (a, b, whole): (usize, usize, bool) = kani::any();
    kani::assume(a < ALL.len() && b < ALL.len());
    let (one, other) = (missed(ALL[a], whole).map(code), missed(ALL[b], whole).map(code));
    // 塊の読み手には、`/` で始まらない名前と `[*]` は同じ答え。
    let rooted = |miss| !whole && matches!(miss, Miss::Slash | Miss::Star);
    assert_eq!(one == other, a == b || rooted(ALL[a]) && rooted(ALL[b]));
    assert_eq!(one.is_none(), ALL[a] == Miss::Unmeasured);
    assert!(one.is_none_or(|code| code >> 31 == 1));
    // 全体の読み手と塊の読み手で違うのは、`/` で始まらない名前だけ。
    assert_eq!(missed(ALL[a], false) == missed(ALL[a], true), ALL[a] != Miss::Slash);
    assert!(missed(Miss::Broken(Fault::Short), whole).is_some_and(|refusal| code(refusal) >> 31 == 1));
}

/// 全ての種類と値で: PROPVARIANT は種類・0 の予約・二つの語で、並びにするのは種類の上のバイトだけを変える。
#[kani::proof]
#[kani::unwind(17)]
fn wic_variants_keep_their_words() {
    let (kind, first, second): (u8, u32, u32) = kani::any();
    let one = laid(kind, Words { first, second });
    assert_eq!(one[..8], [kind, 0, 0, 0, 0, 0, 0, 0]);
    assert!(one[8..12] == first.to_le_bytes() && one[12..] == second.to_le_bytes());
    let many = vector(one);
    assert!(many[..2] == [kind, 0x10] && many[2..] == one[2..]);
}
