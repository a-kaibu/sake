use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{AccessMask, Capacity, Flags, Index, InfoClass, Psid, Revision};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use crate::acl::memory::{read_acl, valid_acl};
use super::{
    add_access_allowed_ace, add_access_allowed_ace_ex, add_access_denied_ace, add_access_denied_ace_ex, add_ace, get_ace, get_acl_information, initialize_acl, is_valid_acl,
};

const ACL: Va = Va::new(0x100);
const LIST: Va = Va::new(0x600);
const SID: u32 = 0x400;
const OUT: u32 = 0x80;

const FULL: Answer = Answer::fail(WinError::ALLOTTED_SPACE_EXCEEDED, 0);

/// 足す許可か拒みの項目。
#[derive(Clone, Debug)]
struct Added {
    deny: bool,
    flags: Option<u8>,
    mask: u32,
    parts: Vec<u32>,
}

impl Added {
    fn sid(&self) -> Vec<u8> {
        let count = u8::try_from(self.parts.len()).unwrap();
        [1, count, 0, 0, 0, 0, 0, 5].into_iter().chain(self.parts.iter().flat_map(|part| part.to_le_bytes())).collect()
    }

    fn bytes(&self) -> Vec<u8> {
        let sid = self.sid();
        let [low, high] = u16::try_from(sid.len().saturating_add(8)).unwrap().to_le_bytes();
        [&[u8::from(self.deny), self.flags.unwrap_or(0), low, high][..], &self.mask.to_le_bytes(), &sid].concat()
    }

    /// 旗の無い項目は Ex でない関数で足す。
    fn put(&self, heap: &mut SoleHeap) -> Answer {
        heap.guest().write(Va::new(SID), &self.sid()).unwrap();
        let (revision, mask, sid) = (Revision(2), AccessMask(self.mask), Psid(SID));
        let done = match (self.flags, self.deny) {
            (None, false) => add_access_allowed_ace(heap.guest(), (ACL, revision, mask, sid)),
            (None, true) => add_access_denied_ace(heap.guest(), (ACL, revision, mask, sid)),
            (Some(flags), false) => add_access_allowed_ace_ex(heap.guest(), (ACL, revision, Flags(u32::from(flags)), mask, sid)),
            (Some(flags), true) => add_access_denied_ace_ex(heap.guest(), (ACL, revision, Flags(u32::from(flags)), mask, sid)),
        };
        done.unwrap()
    }
}

fn added() -> impl Strategy<Value = Added> {
    (any::<bool>(), prop::option::of(0u8..0x20), any::<u32>(), prop::collection::vec(any::<u32>(), 0..6)).prop_map(|(deny, flags, mask, parts)| Added { deny, flags, mask, parts })
}

/// 大きさ `size` の空の一覧。
fn begun(size: u32) -> SoleHeap {
    let mut heap = SoleHeap::new();
    assert_eq!(initialize_acl(heap.guest(), (ACL, Capacity(size), Revision(2))), Ok(Answer::new(1)));
    heap
}

fn len<T>(bytes: &[T]) -> u32 {
    u32::try_from(bytes.len()).unwrap()
}

proptest! {
    /// 足した項目は一覧の中に順に続き、入らなくなれば何も変えずに断る。使った大きさと空きは一覧の大きさになる。
    #[test]
    fn entries_are_added_in_order(adds in prop::collection::vec(added(), 0..10), size in 8u32..200) {
        let mut heap = begun(size);
        let size = size & !3;
        let mut expected = Vec::new();
        let mut places = Vec::new();
        for add in &adds {
            let bytes = add.bytes();
            let used = len(&expected).saturating_add(8);
            if used.saturating_add(len(&bytes)) > size {
                prop_assert_eq!(add.put(&mut heap), FULL);
                continue;
            }
            prop_assert_eq!(add.put(&mut heap), Answer::new(1));
            expected.extend(bytes);
            prop_assert_eq!(get_ace(heap.guest(), (ACL, Index(len(&places)), WordOut::narrow(Va::new(OUT)))), Ok(Answer::new(1)));
            prop_assert_eq!(heap.guest().words(Va::new(OUT)), Ok([ACL.get().saturating_add(used)]));
            places.push(used);
        }
        let (held, used) = (len(&places), len(&expected).saturating_add(8));
        prop_assert_eq!(heap.read(ACL.wrapping_add(8), len(&expected)), expected);
        let whole = Some(heap.read(ACL, size));
        prop_assert_eq!(read_acl(&mut heap.guest(), ACL), Ok(whole.clone()));
        prop_assert_eq!(valid_acl(&mut heap.guest(), ACL), Ok(whole));
        prop_assert_eq!(read_acl(&mut heap.guest(), Va::new(0)), Ok(None));
        prop_assert_eq!(is_valid_acl(heap.guest(), (ACL,)), Ok(Answer::new(1)));
        prop_assert_eq!(get_ace(heap.guest(), (ACL, Index(held), WordOut::narrow(Va::new(OUT)))), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(get_acl_information(heap.guest(), (ACL, Va::new(OUT), Capacity(11), InfoClass(2))), Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        prop_assert_eq!(get_acl_information(heap.guest(), (ACL, Va::new(OUT), Capacity(12), InfoClass(2))), Ok(Answer::new(1)));
        prop_assert_eq!(heap.guest().words(Va::new(OUT)), Ok([held, used, size.saturating_sub(used)]));
    }

    /// 並びは頼んだ番号の項目の前にまとめて入る。途中で終わる並びは断り、大きさ 0 の項目のある並びは扱わない。
    #[test]
    fn a_run_of_entries_is_put_at_its_place(adds in prop::collection::vec(added(), 0..4), run in prop::collection::vec(added(), 1..4), index in 0u32..6) {
        let mut heap = begun(1024);
        for add in &adds {
            prop_assert_eq!(add.put(&mut heap), Answer::new(1));
        }
        let bytes: Vec<u8> = run.iter().flat_map(Added::bytes).collect();
        heap.guest().write(LIST, &bytes).unwrap();
        let call = |heap: &mut SoleHeap, size| add_ace(heap.guest(), (ACL, Revision(4), Index(index), LIST, Capacity(size)));
        prop_assert_eq!(call(&mut heap, len(&bytes).saturating_sub(1)), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(call(&mut heap, len(&bytes)), Ok(Answer::new(1)));
        let mut expected: Vec<Vec<u8>> = adds.iter().map(Added::bytes).collect();
        expected.insert(usize::try_from(index).unwrap().min(adds.len()), bytes);
        let expected = expected.concat();
        prop_assert_eq!(heap.read(ACL, 1), vec![4]);
        prop_assert_eq!(heap.read(ACL.wrapping_add(8), len(&expected)), expected);
        heap.guest().write(LIST, &[0; 4]).unwrap();
        prop_assert!(matches!(call(&mut heap, 8), Err(Halt::Refused(_))));
    }
}
