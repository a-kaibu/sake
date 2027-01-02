use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake::win::api::Dll;
use sake::win::leaf::Lender as _;

use sake_save::{read_with, write};

use super::{All, Own, Parts, SHELF};

#[test]
fn borrowing_what_is_kept_makes_no_state() {
    let mut parts = Parts::default();
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    assert!(parts.lend_kept(process, Dll::Dsound).is_none());
    assert!(parts.own.is_empty(), "終わりの片付けは状態を作らない");
    assert!(parts.lend(process, Dll::Dsound).is_some());
    assert!(parts.lend_kept(process, Dll::Dsound).is_some());
    assert!(parts.forget(process).is_empty());
    assert!(parts.lend_kept(process, Dll::Dsound).is_none());
}

#[test]
fn every_dll_comes_back() {
    let saved = write(&Own::default());
    assert_eq!(read_with::<Own>(&saved, &[&SHELF]).map(|back| write(&back)), Ok(saved));
    let saved = write(&All::default());
    assert_eq!(read_with::<All>(&saved, &[&SHELF]).map(|back| write(&back)), Ok(saved));
}
