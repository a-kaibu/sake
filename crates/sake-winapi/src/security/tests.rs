//! SECURITY_ATTRIBUTES の読み方の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{inherits, plain};
use crate::cases::CoreCase;
use crate::guest::{Guest, Va};
use crate::portable::{Portable as _, SecurityIn};
use crate::step::Halt;
use crate::word::Word;

const AT: u32 = 0x1000;

proptest! {
    #[test]
    fn the_inherit_flag_is_read_at_both_widths(flag in 0_u32..4, wide: bool, descriptor in 0_u32..2) {
        let width = if wide { 8_usize } else { 4 };
        let mut bytes = vec![0_u8; width];
        bytes.extend(u64::from(descriptor).to_le_bytes().into_iter().take(width));
        bytes.extend(flag.to_le_bytes());
        bytes.resize(24, 0);
        let mut memory: BTreeMap<u32, u8> = (AT..).zip(bytes).collect();
        let security = if wide { SecurityIn::from_slot(u64::from(AT), Word::Wide).unwrap() } else { SecurityIn::narrow(Va::new(AT)) };
        let found = inherits(Guest::sole(&mut memory), security);
        let expected = match (descriptor, flag) {
            (1, _) => Err(Halt::Refused(CoreCase::SecurityDescriptorGiven.into())),
            (_, 0 | 1) => Ok(flag == 1),
            _ => Err(Halt::Refused(CoreCase::InheritFlagNotZeroOrOne.into())),
        };
        prop_assert_eq!(found, expected);
        prop_assert_eq!(inherits(Guest::sole(&mut memory), SecurityIn::narrow(Va::new(0))), Ok(false));
    }

    /// 記述子の欄のほかは読まない: 欄だけが読めて 0 なら通る。
    #[test]
    fn only_the_descriptor_matters(wide: bool, descriptor: u32) {
        let (width, security) = if wide { (8_u32, SecurityIn::from_slot(u64::from(AT), Word::Wide).unwrap()) } else { (4, SecurityIn::narrow(Va::new(AT))) };
        let field = u64::from(descriptor).to_le_bytes();
        let mut memory: BTreeMap<u32, u8> = (AT.saturating_add(width)..AT.saturating_add(width).saturating_add(width)).zip(field).collect();
        let expected = if descriptor == 0 { Ok(()) } else { Err(Halt::Refused(CoreCase::SecurityDescriptorGiven.into())) };
        prop_assert_eq!(plain(Guest::sole(&mut memory), security), expected);
        prop_assert!(matches!(plain(Guest::sole(&mut BTreeMap::new()), security), Err(Halt::Refused(_))));
    }
}
