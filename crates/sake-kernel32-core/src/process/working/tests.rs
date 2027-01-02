//! Windows で測った大きさ (guest/procinfo.golden の set)。

use proptest::prelude::*;

use super::{Change, Limits, resized};

#[test]
fn measured_sizes() {
    let to = |least, most| Ok(Change::To(Limits { least, most }));
    let cases = [
        ((1, 2), to(0x14000, 0x14000)),
        ((0x1000, 0x10_0000), to(0x14000, 0x10_0000)),
        ((0x10_0800, 0x10_0400), to(0x10_0000, 0x10_0000)),
        ((0x20_0000, 0x1f_ffff), Ok(Change::Invalid)),
        ((0x10_0000, u32::MAX), to(0x10_0000, u32::MAX)),
        ((u32::MAX, 0x40_0000), Ok(Change::Invalid)),
        ((u32::MAX, u32::MAX), Ok(Change::Keep)),
        ((0, 0x40_0000), Ok(Change::Invalid)),
        ((0x10_0000, 0x7fff_ffff), to(0x10_0000, 0x7fff_f000)),
    ];
    for ((least, most), expected) in cases {
        assert_eq!(resized(Limits { least, most }), expected, "{least:#x} {most:#x}");
    }
}

proptest! {
    #[test]
    fn a_placed_size_is_ordered(least in any::<u32>(), most in any::<u32>()) {
        if let Ok(Change::To(limits)) = resized(Limits { least, most }) {
            prop_assert!(limits.least <= limits.most);
        }
    }
}
