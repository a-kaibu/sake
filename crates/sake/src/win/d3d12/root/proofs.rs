//! 根の署名の規則の Kani の証明。

use super::verify::{Binding, Fault, Next, Place, Stage, descriptor_flags, filter_known, filter_unnormalized, meets, placed, range_flags, root_flags};
use super::{Class, Descriptor, Range, Sampler, Version};

/// 版の番号は 1〜3 だけが版になり、版の番号に戻すと元の数。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_versions_round_trip() {
    let number: u32 = kani::any();
    match Version::of(number) {
        Some(version) => assert!(version.number() == number),
        None => assert!(!(1..=3).contains(&number)),
    }
}

/// 根の記述子の番号は 2〜4 だけが記述子になり、番号に戻すと元の数。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_descriptors_round_trip() {
    let number: u32 = kani::any();
    match Descriptor::of(number) {
        Some(kind) => assert!(kind.number() == number),
        None => assert!(!(2..=4).contains(&number)),
    }
}

/// サンプラーの 13 語と旗は、欄に分けて戻しても変わらない。
#[kani::proof]
#[kani::unwind(53)]
fn d3d12_sampler_words_round_trip() {
    let words: [u32; 13] = kani::any();
    let flags: u32 = kani::any();
    let sampler = Sampler::of(words, flags);
    assert!(sampler.words() == words && sampler.flags == flags);
}

/// 通る根の旗は下の 12 ビットと一番上のビットだけで、通った局所の署名には他の旗が無い。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_root_flags_follow_the_masks() {
    let flags: u32 = kani::any();
    match root_flags(flags) {
        Ok(local) => assert!(local == (flags == 0x80) && (local || flags & 0x80 == 0) && flags & 0x7FFF_FFFF <= 0xFFF),
        Err(Fault::LocalCombined(told)) => assert!(told == flags && flags & 0x80 != 0 && flags != 0x80),
        Err(fault) => assert!(fault == Fault::RootFlags(flags)),
    }
}

/// 根の記述子が通す旗は 0・2・4・8 の四つだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_descriptor_flags_take_one_data_flag() {
    let flags: u32 = kani::any();
    assert!(descriptor_flags(flags).is_ok() == matches!(flags, 0 | 2 | 4 | 8));
}

/// 範囲が通す旗。サンプラーは 0 と DESCRIPTORS_VOLATILE だけ、他は DATA_* が一つまでで、DESCRIPTORS_* は二つ同時に無く、
/// DESCRIPTORS_VOLATILE は DATA_STATIC と並ばない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_range_flags_follow_the_kind() {
    let (kind, flags): (u32, u32) = kani::any();
    let passed = if kind == 3 {
        matches!(flags, 0 | 1)
    } else {
        matches!(flags, 0..=5 | 8 | 0x1_0000 | 0x1_0002 | 0x1_0004 | 0x1_0008) && flags != 6
    };
    assert!(range_flags(kind, flags).is_ok() == passed);
}

/// 通った範囲は空でなく、数のある範囲の終わりの登録は 32 ビットに収まり、次の位置は 2 の 32 乗を越えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_ranges_stay_in_the_registers() {
    let range = Range { kind: 0, count: kani::any(), base: kani::any(), space: 0, flags: 0, offset: kani::any() };
    let from: u64 = kani::any();
    kani::assume(from <= 1 << 32);
    let next = if kani::any() { Next::At(from) } else { Next::Nowhere };
    if let Ok(after) = placed(&range, next, Place::Parameter(0)) {
        assert!(range.count != 0);
        match after {
            Next::At(end) => {
                assert!(range.count != u32::MAX && u64::from(range.base) + u64::from(range.count) <= 1 << 32);
                assert!(end <= 1 << 32 && end >= u64::from(range.count));
            }
            Next::Nowhere => assert!(range.count == u32::MAX),
        }
    }
}

/// 知っているフィルターは九つの元に四つの還元を足した 36 で、正規化しない座標に使えるのはその中の六つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_filters_are_the_thirty_six() {
    let filter: u32 = kani::any();
    let base = filter & !0x180;
    assert!(filter_known(filter) == matches!(base, 0 | 1 | 4 | 5 | 0x10 | 0x11 | 0x14 | 0x15 | 0x55));
    assert!(filter_unnormalized(filter) == matches!(filter, 0 | 0x14 | 0x100 | 0x114 | 0x180 | 0x194));
}

/// 任意の段の登録。
fn binding() -> Binding {
    let stage = Stage::of(kani::any_where(|number: &u32| *number < 8)).unwrap();
    let class = if kani::any() { Class::Cbv } else { Class::Srv };
    Binding { class, space: kani::any(), stage, first: kani::any(), last: kani::any(), place: Place::Parameter(0) }
}

/// 重なりは向きに依らず、重なる二つの区間には共通の登録がある。
#[kani::proof]
#[kani::unwind(1)]
fn d3d12_overlap_is_symmetric() {
    let (one, two) = (binding(), binding());
    kani::assume(one.first <= one.last && two.first <= two.last);
    let met = meets(&one, &two).is_some();
    assert!(met == meets(&two, &one).is_some());
    if met {
        let shared = one.first.max(two.first);
        assert!(shared <= one.last && shared <= two.last);
    }
}
