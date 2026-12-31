use proptest::prelude::*;
use sake_kernel32_core::handles::{Handles, Object};
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{AccessMask, Handle, Psd};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{Judging, PRIVILEGE_SET, access_check, are_all_accesses_granted, are_any_accesses_granted, map_generic_mask};
use crate::account::{Account, USER_NAME};
use crate::descriptor::Head;
use crate::token::{Kind, Level, Rights};

const DESCRIPTOR: u32 = 0x100;
const OWNER: u32 = 0x200;
const MAPPING: Va = Va::new(0x300);
const PRIVILEGES: Va = Va::new(0x400);
const SIZE: Va = Va::new(0x440);
const GRANTED: Va = Va::new(0x444);
const STATUS: Va = Va::new(0x448);

/// 利用者が所有者で組もある、一覧の無い記述子。
fn placed(wide: bool, size: u32) -> SoleHeap {
    let mut heap = SoleHeap::new();
    let mut guest = heap.guest();
    guest.write(Va::new(OWNER), &Account::by_name(USER_NAME).unwrap().sid()).unwrap();
    let head = Head { owner: OWNER, group: OWNER, ..Head::EMPTY };
    if wide { guest.write(Va::new(DESCRIPTOR), &head.bytes_wide()) } else { guest.write(Va::new(DESCRIPTOR), &head.bytes()) }.unwrap();
    guest.write_words(MAPPING, &[1, 2, 4, 0x1F_FFFF]).unwrap();
    guest.write_words(SIZE, &[size]).unwrap();
    heap
}

/// `kind` のトークンに `desired` を求める。
fn check(heap: &mut SoleHeap, kind: Option<(u32, Kind)>, desired: u32, wide: bool) -> Result<Answer, Halt> {
    let mut handles = Handles::default();
    let token = kind.map_or(Handle(0), |(rights, kind)| handles.insert(Object::Token(Rights::granted(rights), kind)).unwrap());
    let judging = Judging { guest: heap.guest(), word: if wide { Word::Wide } else { Word::Narrow }, handles: &handles, elevated: false };
    access_check(judging, (Psd(DESCRIPTOR), token, AccessMask(desired), MAPPING, PRIVILEGES, SIZE, GRANTED, STATUS))
}

const USABLE: Option<(u32, Kind)> = Some((8, Kind::Impersonation(Level::Impersonation)));

proptest! {
    /// 一覧の無い記述子は求めた権利をそのまま与え、何も求めなければ拒む。特権の組が小さければ要る大きさを答える。
    #[test]
    fn a_missing_list_grants_what_is_asked(desired in 0u32..0x20_0000, size in 0u32..40, wide: bool) {
        let mut heap = placed(wide, size);
        let done = check(&mut heap, USABLE, desired, wide).unwrap();
        if size < PRIVILEGE_SET {
            prop_assert_eq!(done, Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
            prop_assert_eq!(heap.guest().words(SIZE), Ok([PRIVILEGE_SET]));
            return Ok(());
        }
        prop_assert_eq!(done, if desired == 0 { Answer::fail(WinError::ACCESS_DENIED, 1) } else { Answer::new(1) });
        prop_assert_eq!(heap.guest().words(GRANTED), Ok([desired, u32::from(desired != 0)]));
        prop_assert_eq!(heap.guest().words(PRIVILEGES), Ok([0, 0]));
    }

    /// 問う権利のある、識別の水準以上のなりすましのトークンだけが判定に使える。
    #[test]
    fn only_impersonation_tokens_are_judged(level in 0u32..4, primary: bool, query: bool, open: bool) {
        let mut heap = placed(false, PRIVILEGE_SET);
        let kind = if primary { Kind::Primary } else { Kind::Impersonation(Level::from_number(level).unwrap()) };
        let expected = if !open {
            Answer::fail(WinError::INVALID_HANDLE, 0)
        } else if !query {
            Answer::fail(WinError::ACCESS_DENIED, 0)
        } else if primary {
            Answer::fail(WinError::NO_IMPERSONATION_TOKEN, 0)
        } else if level == 0 {
            Answer::fail(WinError::BAD_IMPERSONATION_LEVEL, 0)
        } else {
            Answer::new(1)
        };
        prop_assert_eq!(check(&mut heap, open.then_some((if query { 8 } else { 4 }, kind)), 1, false), Ok(expected));
    }

    /// 総称の権利だけが読み替わる。無ければ写像に触れない。全てを持つのは、足りない旗が無いとき。
    #[test]
    fn a_mask_is_mapped_in_place(mask: u32, mapping: [u32; 4], held: u32) {
        let mut heap = SoleHeap::new();
        heap.guest().write_words(SIZE, &[mask]).unwrap();
        heap.guest().write_words(MAPPING, &mapping).unwrap();
        let at = if mask >> 28 == 0 { Va::new(0) } else { MAPPING };
        prop_assert_eq!(map_generic_mask(heap.guest(), (SIZE, at)), Ok(Answer::new(0)));
        let bits = [0x8000_0000u32, 0x4000_0000, 0x2000_0000, 0x1000_0000];
        let expected = bits.iter().zip(mapping).filter(|(bit, _)| mask & **bit != 0).fold(mask & 0x0FFF_FFFF, |sum, (_, mapped)| sum | mapped);
        prop_assert_eq!(heap.guest().words(SIZE), Ok([expected]));
        prop_assert_eq!(are_all_accesses_granted(heap.guest(), (AccessMask(held), AccessMask(mask))), Ok(Answer::new(u32::from(mask & !held == 0))));
        prop_assert_eq!(are_any_accesses_granted(heap.guest(), (AccessMask(held), AccessMask(mask))), Ok(Answer::new(u32::from(mask & held != 0))));
    }
}
