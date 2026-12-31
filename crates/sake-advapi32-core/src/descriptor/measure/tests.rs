use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::Psd;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use crate::descriptor::Head;
use crate::descriptor::tests::described;
use super::{get_security_descriptor_length, is_valid_security_descriptor};

const AT: u32 = 0x100;
const OWNER: u32 = 0x200;
const GROUP: u32 = 0x300;
const DACL: u32 = 0x400;

/// 所有者・組・許可の一覧のある記述子を置く。
fn placed(owner: Option<u8>, group: Option<u8>, dacl: Option<u16>, wide: bool) -> SoleHeap {
    let mut heap = SoleHeap::new();
    let mut guest = heap.guest();
    for (at, count) in [(OWNER, owner), (GROUP, group)] {
        guest.write(Va::new(at), &[1, count.unwrap_or(0)]).unwrap();
    }
    let [low, high] = dacl.unwrap_or(0).to_le_bytes();
    guest.write(Va::new(DACL), &[2, 0, low, high, 0, 0, 0, 0]).unwrap();
    let head = Head {
        control: if dacl.is_some() { 4 } else { 0 },
        owner: if owner.is_some() { OWNER } else { 0 },
        group: if group.is_some() { GROUP } else { 0 },
        dacl: DACL,
        ..Head::EMPTY
    };
    if wide { guest.write(Va::new(AT), &head.bytes_wide()) } else { guest.write(Va::new(AT), &head.bytes()) }.unwrap();
    heap
}

proptest! {
    /// 長さは、頭と SID と、4 の倍数に切り上げた一覧の和。
    #[test]
    fn a_descriptor_is_as_long_as_its_parts(owner: Option<u8>, group: Option<u8>, dacl: Option<u16>, wide: bool) {
        let mut heap = placed(owner, group, dacl, wide);
        let sid = |count: Option<u8>| count.map_or(0, |count| u32::from(count).saturating_mul(4).saturating_add(8));
        let expected = [if wide { 40 } else { 20 }, sid(owner), sid(group), dacl.map_or(0, |size| u32::from(size).next_multiple_of(4))].iter().sum();
        prop_assert_eq!(get_security_descriptor_length(described(&mut heap, wide), (Psd(AT),)), Ok(Answer::new(expected)));
    }

    /// 正しいのは、所有者と組の部分が 15 個までで、一覧が頭より小さくないとき。
    #[test]
    fn a_descriptor_is_valid_when_its_parts_are(owner in prop::option::of(0u8..20), group in prop::option::of(0u8..20), dacl in prop::option::of(0u16..20), wide: bool) {
        let mut heap = placed(owner, group, dacl, wide);
        let valid = [owner, group].iter().flatten().all(|count| *count <= 15) && dacl.is_none_or(|size| size >= 8);
        let expected = if valid { Answer::new(1) } else { Answer::fail(WinError::INVALID_SECURITY_DESCR, 0) };
        prop_assert_eq!(is_valid_security_descriptor(described(&mut heap, wide), (Psd(AT),)), Ok(expected));
        prop_assert_eq!(is_valid_security_descriptor(described(&mut heap, wide), (Psd(0),)), Ok(Answer::fail(WinError::INVALID_SECURITY_DESCR, 0)));
    }
}
