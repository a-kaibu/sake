use proptest::prelude::*;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{DataLength, Hfile};
use sake_winapi::guest::Va;
use sake_winapi::portable::OverlappedAt;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Lread, Lwrite, Moving, ReadFile, WriteFile};
use crate::rework::sole::{FILE, SoleFile};
use crate::seek::Seeking;

proptest! {
    /// `_lread` は長さによらず読み、`_lwrite` は長さ 0 だけ長さを変える要求にする。
    #[test]
    fn only_an_empty_write_truncates(len in 0_u32..4, position in 0_u64..64) {
        let mut sole = SoleFile::new(vec![0; 8]);
        let key = sole.key;
        sole.files.seek(key, position);
        let args = (Hfile(FILE.0), Va::new(0x1000), DataLength(len));
        let read = Lread::start(&mut sole, args).unwrap();
        let reads = matches!(read, Step::Ask(Moving::Returned { reading: true, .. }, ()));
        prop_assert!(reads);
        match Lwrite::start(&mut sole, args).unwrap() {
            Step::Ask(Moving::Truncate(asked), ()) => prop_assert_eq!((len, asked.len), (0, position)),
            Step::Ask(Moving::Returned { reading: false, asked }, ()) => prop_assert_eq!(asked.len, len),
            other @ (Step::Done(_) | Step::Ask(..)) => prop_assert!(false, "{other:?}"),
        }
    }

    /// OVERLAPPED の無い読み書きは転送量を 0 にしてから出し、書けない転送量の番地は例外にする。
    #[test]
    fn clears_the_count_first(len in 0_u32..64, before in 1_u32.., writing in any::<bool>()) {
        let mut sole = SoleFile::new(vec![0; 8]);
        let count = Va::new(sole.take(4, true).unwrap().unwrap());
        sole.guest().write(count, &before.to_le_bytes()).unwrap();
        let args = (FILE, Va::new(0x1000), DataLength(len), count, OverlappedAt::narrow(Va::new(0)));
        let step = if writing { WriteFile::start(&mut sole, args) } else { ReadFile::start(&mut sole, args) };
        prop_assert!(matches!(step, Ok(Step::Ask(Moving::Counted(_), ()))));
        prop_assert_eq!(sole.guest().read::<4>(count), Ok([0; 4]));
        let lost = (FILE, Va::new(0x1000), DataLength(len), Va::new(8), OverlappedAt::narrow(Va::new(0)));
        prop_assert!(matches!(ReadFile::start(&mut sole, lost), Err(Halt::Fault(_))));
    }
}
