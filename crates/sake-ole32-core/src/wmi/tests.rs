use proptest::prelude::*;

use sake_winapi::args::{ComObject, Flags, Number};
use sake_winapi::guest::{Guest, Va};

use super::calls::{Instruments, co_set_proxy_blanket};
use super::{IID_LOCATOR, IID_ROW, IID_ROWS, IID_SERVICES, IID_UNKNOWN, Ole32Case, Thing, Wmi, wanted};

#[test]
fn only_the_locator_is_made() {
    assert_eq!(wanted(IID_LOCATOR), Ok(true));
    assert_eq!(wanted(IID_UNKNOWN), Ok(true));
    for other in [IID_SERVICES, IID_ROWS, IID_ROW] {
        assert_eq!(wanted(other), Ok(false));
    }
    assert_eq!(wanted([0; 16]), Err(Ole32Case::WmiInterface));
}

/// 測った引数の形。
const MEASURED: [u32; 7] = [10, 0, 0, 3, 3, 0, 0];

proptest! {
    #[test]
    fn only_the_measured_blanket_on_a_connection_is_set(settings in prop::array::uniform7(0_u32..12), connection in any::<bool>()) {
        let mut wmi = Wmi::default();
        wmi.insert(1, if connection { Thing::Services } else { Thing::Locator });
        let mut memory = sake_ordered::BTreeMap::new();
        let [service, authorization, principal, level, impersonation, identity, capabilities] = settings;
        let answer = co_set_proxy_blanket(
            Instruments { guest: Guest::sole(&mut memory), wmi: &mut wmi },
            (ComObject(1), Number(service), Number(authorization), Va::new(principal), Number(level), Number(impersonation), Va::new(identity), Flags(capabilities)),
        );
        prop_assert_eq!(answer.is_ok(), connection && settings == MEASURED);
    }

    #[test]
    fn a_thing_lives_until_its_last_release(extra in 0_u32..20, this in any::<u32>()) {
        let mut wmi = Wmi::default();
        prop_assert!(wmi.thing(this).is_err());
        wmi.insert(this, Thing::Locator);
        for held in 0..extra {
            prop_assert_eq!(wmi.retain(this).ok(), Some(held.saturating_add(2)));
        }
        for left in (1..=extra).rev() {
            prop_assert_eq!(wmi.drop_one(this).unwrap().map(core::num::NonZeroU32::get), Some(left));
        }
        prop_assert_eq!(wmi.drop_one(this), Ok(None));
        prop_assert!(wmi.is_empty());
        prop_assert!(wmi.drop_one(this).is_err());
    }
}
