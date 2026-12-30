use proptest::prelude::*;
use sake_geom::Size;
use sake_winapi::args::{Hdc, Index};
use sake_winapi::error::WinError;

use super::{Measured, Table, get_device_caps, told};
use crate::dc::Hgdi;

struct Fake {
    object: Option<bool>,
    values: [i32; 128],
}

impl Table for Fake {
    fn is_dc(&self, _: Hgdi) -> Option<bool> {
        self.object
    }

    fn measured(&self) -> Measured<'_> {
        Measured { values: &self.values, first: 0, last: 127, not_dc: WinError::INVALID_HANDLE }
    }

    fn screen(&self) -> Size<i32> {
        Size { width: 1920, height: 1080 }
    }
}

proptest! {
    #[test]
    fn only_the_size_indices_follow_the_screen(index in 0_i32..128) {
        let values = [7; 128];
        let expected = match index {
            8 | 118 => 1920,
            10 | 117 => 1080,
            4 => 508,
            6 => 286,
            _ => 7,
        };
        prop_assert_eq!(told(&values, Size { width: 1920, height: 1080 }, index), expected);
    }

    #[test]
    fn indices_outside_the_measured_range_are_refused(index in 128_u32..1000) {
        let mut fake = Fake { object: Some(true), values: [0; 128] };
        prop_assert!(get_device_caps(&mut fake, (Hdc(1), Index(index))).is_err());
    }
}

#[test]
fn only_dcs_have_capabilities() {
    let mut fake = Fake { object: None, values: [7; 128] };
    assert!(get_device_caps(&mut fake, (Hdc(0), Index(12))).is_ok_and(|answer| answer.value == 0));
    fake.object = Some(false);
    assert!(get_device_caps(&mut fake, (Hdc(1), Index(12))).is_err());
    fake.object = Some(true);
    assert!(get_device_caps(&mut fake, (Hdc(1), Index(12))).is_ok_and(|answer| answer.value == 7));
}
