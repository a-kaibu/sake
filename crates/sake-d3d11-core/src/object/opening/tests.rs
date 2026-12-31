//! 装置を作る方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Hinstance, Revision, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::*;
use super::ten::{SDK_TEN, SDK_TEN_ONE};
use crate::object::testing::{OUT, memory, table, watching, a_device};

proptest! {
    #[test]
    fn only_a_fitting_driver_makes_a_device(kind in 0u32..6, sdk in 6u32..8) {
        let mut objects = table(a_device());
        let mut bytes = memory(0);
        let args = (ComObject(0), ValueType(kind), Hinstance(0), Flags(0), Va::new(0), DataLength(0), Revision(sdk), Va::new(OUT), Va::new(0), Va::new(0));
        let step = CreateDevice::start(watching(&mut objects, &mut bytes), args);
        let asked = matches!(step, Ok(Step::Ask(Screen::Open(_), Born::Writing(..))));
        prop_assert_eq!(asked, kind == WARP && sdk == SDK_VERSION);
        let both = (ComObject(0), ValueType(kind), Hinstance(0), Flags(0), Va::new(0), DataLength(0), Revision(sdk), Va::new(0), Va::new(0), Va::new(OUT), Va::new(0), Va::new(0));
        let step = CreateDeviceAndSwapChain::start(watching(&mut objects, &mut bytes), both);
        let asked = matches!(step, Ok(Step::Ask(Screen::Open(_), _)));
        prop_assert_eq!(asked, kind == WARP && sdk == SDK_VERSION);
    }

    #[test]
    fn an_older_device_needs_its_version(sdk in 28u32..34) {
        let mut objects = table(a_device());
        let mut bytes = memory(0);
        let args = (ComObject(0), ValueType(5), Hinstance(0), Flags(0), Revision(sdk), Va::new(OUT));
        let step = CreateDeviceTen::start(watching(&mut objects, &mut bytes), args);
        let asked = matches!(step, Ok(Step::Ask(Screen::Open(_), _)));
        prop_assert_eq!(asked, sdk == SDK_TEN);
        let one = (ComObject(0), ValueType(5), Hinstance(0), Flags(0), ValueType(0xA100), Revision(sdk), Va::new(OUT));
        let step = CreateDeviceTenOne::start(watching(&mut objects, &mut bytes), one);
        let asked = matches!(step, Ok(Step::Ask(Screen::Open(_), _)));
        prop_assert_eq!(asked, sdk == SDK_TEN_ONE);
    }
}
