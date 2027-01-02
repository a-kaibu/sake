//! `+load` の表の形。

use proptest::prelude::*;

use super::startup_table;
use crate::objc::image::Loading;

proptest! {
    /// 表は、呼び出しごとの 3 語と終わりの 0 と入口、その後ろに `load` の名前で、各呼び出しのセレクタはその名前を指す。
    #[test]
    fn the_table_reads_back(at in 0_u64..1 << 40, calls in proptest::collection::vec((any::<u64>(), any::<u64>()), 0..6), entry: u64) {
        let calls: Vec<Loading> = calls.into_iter().map(|(class, imp)| Loading { class: class | 1, imp }).collect();
        let table = startup_table(at, &calls, entry);
        let words: Vec<u64> = table.chunks_exact(8).map(|word| u64::from_le_bytes(word.try_into().unwrap())).collect();
        prop_assert_eq!(words[calls.len() * 3], 0);
        prop_assert_eq!(words[calls.len() * 3 + 1], entry);
        prop_assert_eq!(&table[(calls.len() * 3 + 2) * 8..], b"load\0");
        for (number, call) in calls.iter().enumerate() {
            let row = &words[number * 3..number * 3 + 3];
            prop_assert_eq!(row[0], call.class);
            prop_assert_eq!(row[2], call.imp);
            prop_assert_eq!(usize::try_from(row[1] - at).unwrap(), (calls.len() * 3 + 2) * 8);
        }
    }
}
