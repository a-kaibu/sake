//! 文字の種類の、任意の印についての性質。

use super::counts;

/// IsChar* の種類: 任意の CT_CTYPE1・CT_CTYPE3 の印と求める印で、仮名でない字は求める印のどれかがあれば真、仮名の字は
/// C1_ALPHA の他の求める印のどれかがあれば真。
#[kani::proof]
#[kani::unwind(1)]
fn user_char_kinds() {
    let [kind, script, wanted]: [u16; 3] = kani::any();
    let kana = script & 0x30 != 0;
    let bit: u16 = kani::any();
    kani::assume(bit < 16);
    let one = 1u16 << bit;
    let single = counts(kind, script, one);
    assert_eq!(single, kind & one != 0 && !(kana && one == 0x100));
    assert!(!(single && wanted & one != 0) || counts(kind, script, wanted));
    assert!(wanted != 0 || !counts(kind, script, wanted));
    assert!(!counts(kind, script, wanted) || kind & wanted != 0);
}
