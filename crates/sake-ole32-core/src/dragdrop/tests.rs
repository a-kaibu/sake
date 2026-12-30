use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;

use super::Endpoints;

/// `serial` 番のスレッド。
fn thread(serial: u8) -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(u64::from(serial)))
}

proptest! {
    /// 番号は 0 でなく重ならない。登録は一度だけ外せ、スレッドの切り離しはそのスレッドの登録だけを登録の順に返す。
    #[test]
    fn a_registration_leaves_once(turns in prop::collection::vec((0_u8..3, 0_u8..3, any::<u32>()), 0..30)) {
        let mut endpoints = Endpoints::default();
        let mut rows: Vec<(u32, u8, u32)> = Vec::new();
        for (kind, owner, target) in turns {
            match kind {
                0 => {
                    let serial = endpoints.open(thread(owner), target);
                    prop_assert!(serial != 0 && rows.iter().all(|row| row.0 != serial));
                    rows.push((serial, owner, target));
                }
                1 => {
                    let Some((serial, _, held)) = rows.pop() else { continue };
                    prop_assert_eq!(endpoints.close(serial), Some(held));
                    prop_assert_eq!(endpoints.close(serial), None);
                }
                _ => {
                    let own: Vec<u32> = rows.iter().filter(|row| row.1 == owner).map(|row| row.2).collect();
                    prop_assert_eq!(endpoints.disconnect(thread(owner)), own);
                    rows.retain(|row| row.1 != owner);
                }
            }
        }
    }
}
