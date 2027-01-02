//! 管理の値の計算の性質。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use super::{Block, Counts, DONE, Formats, Installed, Layout, Object, Offset, PREPARED, Serial, Status, add_kind, addable, local_part};

proptest! {
    #[test]
    fn a_serial_comes_back_from_its_handle(installed in 0..1000u32, serial in 0..1000u32) {
        let installed_drivers = Installed(installed);
        let id = installed_drivers.id(Serial(serial));
        prop_assert_eq!(id, Object::Driver.handle(installed.saturating_add(serial)));
        prop_assert_eq!(id.and_then(|id| installed_drivers.serial(id)), Some(Serial(serial)));
        prop_assert_eq!(Installed(installed.saturating_add(serial).saturating_add(1)).serial(id.unwrap_or_default()), None);
    }

    #[test]
    fn a_field_is_the_sum(base: u32, by: u32) {
        prop_assert_eq!(u64::from(Block(base).field(Offset(by))), u64::from(base).saturating_add(u64::from(by)) & u64::from(u32::MAX));
        prop_assert_eq!(u64::from(Block(base).grown(Offset(by))), u64::from(base).saturating_add(u64::from(by)).min(u64::from(u32::MAX)));
    }

    #[test]
    fn a_wide_layout_counts_each_letter_twice(head in 0..10_000u32, letters in 0..10_000u32) {
        let layout = Layout { head, letters };
        prop_assert_eq!(layout.full(Encoding::Ansi), head.saturating_add(letters));
        prop_assert_eq!(layout.full(Encoding::Wide), head.saturating_add(letters.saturating_mul(2)));
    }

    #[test]
    fn a_total_counts_both(codecs in 0..10_000u32, converters in 0..10_000u32) {
        prop_assert_eq!(Counts { codecs, converters }.total(), codecs.saturating_add(converters));
    }

    #[test]
    fn clearing_a_mark_keeps_the_rest(status: u32) {
        prop_assert_eq!(Status(status).undone() | (status & DONE), status);
        prop_assert_eq!(Status(status).undone() & DONE, 0);
        prop_assert_eq!(Status(status).unprepared() | (status & PREPARED), status);
        prop_assert_eq!(Status(status).unprepared() & PREPARED, 0);
    }

    #[test]
    fn only_the_low_four_bits_add_a_driver(flags: u32) {
        prop_assert_eq!(addable(flags), flags < 16);
        prop_assert_eq!(add_kind(flags), flags & 7);
    }

    #[test]
    fn only_the_local_mark_stays(support: u32) {
        prop_assert_eq!(local_part(support) != 0, support & 0x4000_0000 != 0);
        prop_assert_eq!(local_part(support) | support, support);
    }

    #[test]
    fn formats_are_laid_out_one_after_another(given in 0..0x1_0000u32, room in 0..0x1_0000u32) {
        let formats = Formats { given, room };
        let second = formats.second();
        prop_assert_eq!(second & 3, 0);
        prop_assert!(second >= given.max(18) && second.saturating_sub(given.max(18)) < 4);
        prop_assert_eq!(formats.size(), second.saturating_add(room).saturating_add(4));
    }
}
