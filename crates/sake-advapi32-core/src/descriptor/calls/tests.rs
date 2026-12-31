use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{Bool32, Psd, Psid, Revision};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Answer;

use crate::descriptor::tests::described;
use super::{
    get_security_descriptor_control, get_security_descriptor_dacl, get_security_descriptor_group, get_security_descriptor_owner, initialize_security_descriptor,
    set_security_descriptor_dacl, set_security_descriptor_group, set_security_descriptor_owner, set_security_descriptor_sacl,
};

const AT: Psd = Psd(0x100);
const OUT: Va = Va::new(0x200);
const DEFAULTED: Va = Va::new(0x210);
const PRESENT: Va = Va::new(0x220);
const DONE: Answer = Answer::new(1);

fn begun(wide: bool) -> SoleHeap {
    let mut heap = SoleHeap::new();
    assert_eq!(initialize_security_descriptor(described(&mut heap, wide), (AT, Revision(1))), Ok(DONE));
    heap
}

fn word(heap: &mut SoleHeap, at: Va) -> u32 {
    let [value] = heap.guest().words(at).unwrap();
    value
}

proptest! {
    /// 置いた所有者と組は、どちらの幅でも互いに混ざらずに読み返せる。
    #[test]
    fn a_set_principal_is_got_back(owner: (u32, bool), group: (u32, bool), wide: bool) {
        let mut heap = begun(wide);
        let out = WordOut::narrow(OUT);
        prop_assert_eq!(set_security_descriptor_owner(described(&mut heap, wide), (AT, Psid(owner.0), Bool32(u32::from(owner.1)))), Ok(DONE));
        prop_assert_eq!(set_security_descriptor_group(described(&mut heap, wide), (AT, Psid(group.0), Bool32(u32::from(group.1)))), Ok(DONE));
        prop_assert_eq!(get_security_descriptor_owner(described(&mut heap, wide), (AT, out, DEFAULTED)), Ok(DONE));
        prop_assert_eq!((word(&mut heap, OUT), word(&mut heap, DEFAULTED)), (owner.0, u32::from(owner.1)));
        prop_assert_eq!(get_security_descriptor_group(described(&mut heap, wide), (AT, out, DEFAULTED)), Ok(DONE));
        prop_assert_eq!((word(&mut heap, OUT), word(&mut heap, DEFAULTED)), (group.0, u32::from(group.1)));
    }

    /// 置いた許可の一覧は読み返せ、無くせば番地に触れずに無いと答える。システムの一覧は許可の一覧を変えない。
    #[test]
    fn a_set_list_is_got_back(present: bool, acl: u32, system: u32, defaulted: bool, wide: bool) {
        let mut heap = begun(wide);
        prop_assert_eq!(set_security_descriptor_dacl(described(&mut heap, wide), (AT, Bool32(u32::from(present)), Va::new(acl), Bool32(u32::from(defaulted)))), Ok(DONE));
        prop_assert_eq!(set_security_descriptor_sacl(described(&mut heap, wide), (AT, Bool32(1), Va::new(system), Bool32(0))), Ok(DONE));
        prop_assert_eq!(get_security_descriptor_dacl(described(&mut heap, wide), (AT, PRESENT, WordOut::narrow(OUT), DEFAULTED)), Ok(DONE));
        prop_assert_eq!(word(&mut heap, PRESENT), u32::from(present));
        prop_assert_eq!(word(&mut heap, DEFAULTED), u32::from(present && defaulted));
        prop_assert_eq!(word(&mut heap, OUT), if present { acl } else { 0xCCCC_CCCC });
        prop_assert_eq!(get_security_descriptor_control(described(&mut heap, wide), (AT, OUT, DEFAULTED)), Ok(DONE));
        let flags = 0x10 | if present { 4 } else { 0 } | if present && defaulted { 8 } else { 0 };
        prop_assert_eq!(heap.read(OUT, 2), vec![flags, 0]);
        prop_assert_eq!(word(&mut heap, DEFAULTED), 1);
    }

    /// 版が 1 でない記述子はどの関数も断り、自分に続く形は書き換えだけを断る。
    #[test]
    fn another_revision_is_refused(revision: u8, relative: bool, wide: bool) {
        let mut heap = SoleHeap::new();
        heap.guest().write(Va::new(AT.0), &[0; 40]).unwrap();
        heap.guest().write(Va::new(AT.0), &[revision, 0, 0, if relative { 0x80 } else { 0 }]).unwrap();
        let unknown = Answer::fail(WinError::UNKNOWN_REVISION, 0);
        let read = if revision == 1 { DONE } else { unknown };
        let changed = if revision == 1 && relative { Answer::fail(WinError::INVALID_SECURITY_DESCR, 0) } else { read };
        prop_assert_eq!(get_security_descriptor_owner(described(&mut heap, wide), (AT, WordOut::narrow(OUT), DEFAULTED)), Ok(read));
        prop_assert_eq!(get_security_descriptor_control(described(&mut heap, wide), (AT, OUT, DEFAULTED)), Ok(read));
        prop_assert_eq!(word(&mut heap, DEFAULTED), u32::from(revision));
        prop_assert_eq!(set_security_descriptor_owner(described(&mut heap, wide), (AT, Psid(0), Bool32(0))), Ok(changed));
        let begun = if revision == 1 { DONE } else { unknown };
        prop_assert_eq!(initialize_security_descriptor(described(&mut heap, wide), (AT, Revision(u32::from(revision)))), Ok(begun));
    }
}
