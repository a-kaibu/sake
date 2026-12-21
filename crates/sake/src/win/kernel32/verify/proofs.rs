//! VerSetConditionMask・VerifyVersionInfoW の規則の Kani の検証。

use super::{BUILT, GREATER_EQUAL, MAJOR, MINOR, SP_MAJOR, Verdict, condition_mask, condition_of, verdict};

/// 条件の印は前の値を保ち、一番上のビットの欄へ条件を足して最上位のビットを立てる。9 以上のビットは拒む。
#[kani::proof]
#[kani::unwind(2)]
fn version_condition_mask() {
    let mask: u64 = kani::any();
    let index: u32 = kani::any();
    kani::assume(index < 9);
    let lower: u32 = kani::any();
    let type_mask = (1u32 << index) | (lower & ((1u32 << index) - 1));
    let condition: u8 = kani::any();
    let Some(built) = condition_mask(mask, type_mask, condition) else { panic!("0 から 8 のビットは組む") };
    assert!(built & mask == mask);
    assert!(built & BUILT != 0);
    assert!(condition_of(built, index) == (condition_of(mask, index) | (condition & 7)));
    assert!(condition_mask(mask, 0, condition) == Some(mask));
    let high: u32 = kani::any();
    kani::assume(high >= 9 && high < 32);
    assert!(condition_mask(mask, 1u32 << high, condition).is_none());
}

/// 種類の印 0 は BadArguments、major の条件 0 は成り立つ、組の以上は (6, 2, 0) との辞書の順。
#[kani::proof]
#[kani::unwind(2)]
fn version_verify_answer() {
    let mask: u64 = kani::any();
    let requested: [u32; 5] = kani::any();
    assert!(verdict(0, mask, requested) == Some(Verdict::BadArguments));
    assert!(verdict(MAJOR, mask & !(7 << 3), requested) == Some(Verdict::Holds));
    let ge = u64::from(GREATER_EQUAL);
    let all = BUILT | ge | (ge << 3) | (ge << 15);
    let [major, minor, _, _, sp] = requested;
    let expected = if (major, minor, sp) <= (6, 2, 0) { Verdict::Holds } else { Verdict::Older };
    assert!(verdict(MAJOR | MINOR | SP_MAJOR, all, requested) == Some(expected));
}
