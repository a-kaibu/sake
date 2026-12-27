use proptest::prelude::*;

use super::{change, most, read, size, write, Change, Event};
use crate::errno::Errno;
use crate::robust::Width;

proptest! {
    #[test]
    fn events_are_laid_out_as_linux_does(events in any::<u32>(), data in any::<u64>(), narrow in any::<bool>(), number in 0_u32..6, wanted in any::<u32>()) {
        let word = if narrow { Width::Narrow } else { Width::Long };
        let bytes = write(Event { events, data }, word);
        prop_assert_eq!(bytes.len(), size(word));
        prop_assert_eq!(read(&bytes, word), Ok(Event { events, data }));
        prop_assert_eq!(read(bytes.get(..3).unwrap_or_default(), word), Err(Errno::BadAddress));
        let changes = [(1, Change::Add), (2, Change::Delete), (3, Change::Modify)];
        prop_assert_eq!(change(number), changes.iter().find(|(known, _)| *known == number).map(|(_, change)| *change));
        let limit = if narrow { 178_956_970 } else { 134_217_727 };
        prop_assert_eq!(most(wanted, word).is_ok(), wanted > 0 && wanted <= limit);
    }
}
