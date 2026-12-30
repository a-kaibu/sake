use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::canvas::fake::Fake;

proptest! {
    #[test]
    fn a_lent_surface_keeps_what_is_written(side in 1u32..5, value in 0u32..0x100_0000, clipped in any::<bool>()) {
        let mut fake = Fake::default();
        let (dc, bitmap) = (Hgdi(10), Hgdi(11));
        fake.memory_dc((dc, bitmap), side);
        let mut memory = BTreeMap::<u32, u8>::new();
        let lent = if clipped { lend(&fake, Sheet::Dc(dc)) } else { lend_unclipped(&fake, Sheet::Dc(dc)) }.expect("借りる");
        prop_assert_eq!((lent.size(), lent.on_device(), lent.colored()), (Size { width: side, height: side }, true, true));
        prop_assert!(!lent.clip().is_empty());
        let values = vec![value; sake_num::host_len(side)];
        lent.write(&mut fake, &mut Guest::sole(&mut memory), 0..1, &values).expect("書く");
        prop_assert_eq!(lent.read(&mut fake, &mut Guest::sole(&mut memory), 0..1).expect("読む"), values);
        prop_assert_eq!(client_extent(&fake, Sheet::Dc(dc)), None);
        prop_assert!(matches!(lend(&fake, Sheet::Dc(Hgdi(99))), Err(Halt::Refused(_))));
    }
}
