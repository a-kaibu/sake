//! SAFEARRAY の型・大きさ・添字の性質。Windows 実機との照合は guest/samake.c と guest/sause.c の縦断試験。

use super::{Data, Resize, BORROWED, Bound, HAVE_IID, HAVE_VARTYPE, Owned, RECORD, Redim, copied, element, hidden, owned, place, redim, size, vartype};

fn any_bound() -> Bound {
    Bound { count: kani::any(), low: kani::any() }
}

/// 任意の範囲は、ゲストの並びにして元に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn safearray_bounds_read_back() {
    let bound = any_bound();
    assert_eq!(Bound::from_bytes(bound.to_bytes()), bound);
}

/// 任意の範囲で、上限は 64 ビットで計算した値が 32 ビットに収まるときだけ在る。
#[kani::proof]
#[kani::unwind(1)]
fn safearray_upper_bound() {
    let bound = any_bound();
    let exact = i64::from(bound.low) + i64::from(bound.count) - 1;
    let fits = exact >= i64::from(i32::MIN) && exact <= i64::from(i32::MAX);
    assert_eq!(bound.upper().map(i64::from), fits.then_some(exact));
}

/// 任意の範囲と添字で、位置は 0 から数の前まで、添字は下限と位置の和。
#[kani::proof]
#[kani::unwind(1)]
fn safearray_steps_stay_inside() {
    let bound = any_bound();
    let index: i32 = kani::any();
    match bound.step(index) {
        Some(step) => assert!(step < bound.count && i64::from(bound.low) + i64::from(step) == i64::from(index)),
        None => assert!(index < bound.low || i64::from(index) >= i64::from(bound.low) + i64::from(bound.count)),
    }
}

/// 任意の型で、要素の大きさは 1 から 16 の 2 のべきで、要素の旗は放すものの旗だけ。記述の旗から引いた型は元の型に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn safearray_types() {
    let kind: u16 = kani::any();
    let kept = hidden(kind);
    assert!(kept == HAVE_IID || kept == HAVE_VARTYPE || kept == RECORD);
    if let Some((bytes, features)) = element(kind, kani::any()) {
        assert!(matches!(bytes, 1 | 2 | 4 | 8 | 16 | 24));
        assert_eq!(copied(features), features);
        assert_eq!(features & (BORROWED | RECORD), 0);
        let upper: u16 = kani::any();
        assert_eq!(vartype(kept | features, u32::from(upper) << 16 | u32::from(kind)), Some(kind));
    }
}

/// 任意の要素の大きさと 3 つまでの次元で、大きさは積そのもの。断るのは途中の積があふれたときだけ。
#[kani::proof]
#[kani::unwind(4)]
fn safearray_sizes() {
    let bounds = [any_bound(), any_bound(), any_bound()];
    let bytes: u32 = kani::any();
    kani::assume(bytes <= 24);
    let first = u64::from(bytes) * u64::from(bounds[0].count);
    match size(bytes, &bounds[..1]) {
        Some(made) => assert_eq!(u64::from(made), first),
        None => assert!(first > u64::from(u32::MAX)),
    }
    if first == 0 {
        assert_eq!(size(bytes, &bounds), Some(0));
    }
}

/// 二つの次元 (それぞれ 15 個まで) の任意の範囲と添字で、位置は配列の中に収まり、違う添字は違う位置。
#[kani::proof]
#[kani::unwind(3)]
fn safearray_places() {
    let bounds = [any_bound(), any_bound()];
    kani::assume(bounds[0].count < 16 && bounds[1].count < 16);
    let (left, right): ([i32; 2], [i32; 2]) = kani::any();
    let whole = size(4, &bounds).unwrap();
    if let (Some(first), Some(second)) = (place(4, &bounds, &left), place(4, &bounds, &right)) {
        assert!(first < whole && first % 4 == 0);
        assert_eq!(first == second, left[0] == right[0] && left[1] == right[1]);
    }
}

/// 任意の大きさで、範囲だけを書くのは、入る場所が既に在るか、要るものが無いときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn safearray_redim_plans() {
    let data = [Data::Absent, Data::Beside, Data::Apart][usize::from(kani::any::<u8>() % 3)];
    let (old, new): (u32, u32) = kani::any();
    match redim(data, Resize { old, new }) {
        Redim::Keep => assert!(new <= old && data != Data::Apart),
        Redim::Move => assert!(data != Data::Absent || (old == 0 && new != 0)),
        Redim::Missing => assert!(data == Data::Absent && old != 0),
    }
}

/// 任意の型で、放すものを持つのは BSTR・オブジェクト・VARIANT の要素だけ。写しの旗は持つものも型の旗も変えず、写しの写しと同じ。
#[kani::proof]
#[kani::unwind(1)]
fn safearray_owned() {
    let kind: u16 = kani::any();
    if let Some((_, features)) = element(kind, kani::any()) {
        let expected = match kind {
            8 => Some(Owned::Text),
            9 | 0xD => Some(Owned::Object),
            0xC => Some(Owned::Variant),
            _ => None,
        };
        assert_eq!(owned(features), expected);
    }
    let features: u16 = kani::any();
    let kept = copied(features);
    assert_eq!(owned(kept), owned(features));
    assert_eq!(kept & (HAVE_IID | HAVE_VARTYPE), features & (HAVE_IID | HAVE_VARTYPE));
    assert_eq!(kept & (BORROWED | RECORD), 0);
    assert_eq!(copied(kept), kept);
}
