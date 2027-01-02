//! VerSetConditionMask・VerifyVersionInfoW の規則の Kani の検証。

use super::{BUILT, GREATER_EQUAL, MAJOR, MINOR, Requested, SP_MAJOR, SP_MINOR, Verdict, condition_mask, condition_of, verdict};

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

/// 種類の印 0 は BadArguments、major の条件 0 は成り立つ、組の以上は (6, 2, 0, 0) から選んだ欄との辞書の順。
#[kani::proof]
#[kani::unwind(5)]
fn version_verify_answer() {
    let mask: u64 = kani::any();
    let values: [u32; 6] = kani::any();
    let requested = Requested(values);
    assert!(verdict(0, mask, requested) == Some(Verdict::BadArguments));
    assert!(verdict(MAJOR, mask & !(7 << 3), requested) == Some(if major == 6 { Verdict::Holds } else { Verdict::Older }));
    let ge = u64::from(GREATER_EQUAL);
    let all = BUILT | ge | (ge << 3) | (ge << 12) | (ge << 15);
    let [major, minor, _, _, sp_major, sp_minor] = values;
    let answer = |holds: bool| Some(if holds { Verdict::Holds } else { Verdict::Older });
    assert!(verdict(MAJOR | MINOR | SP_MAJOR | SP_MINOR, all, requested) == answer((major, minor, sp_major, sp_minor) <= (6, 2, 0, 0)));
    assert!(verdict(MAJOR | MINOR | SP_MAJOR, all, requested) == answer((major, minor, sp_major) <= (6, 2, 0)));
    assert!(verdict(MAJOR | MINOR, all, requested) == answer((major, minor) <= (6, 2)));
    assert!(verdict(SP_MINOR, all, requested) == answer(sp_minor == 0));
    assert!(verdict(MAJOR | MINOR, mask & !(7 << 3), requested).is_none());
    assert!(condition_of(all, 0) == GREATER_EQUAL);
}
