//! `+load` の表の形。

use proptest::prelude::*;

use super::{Startup, startup_table};
use crate::objc::image::Loading;

proptest! {
    /// 表は、呼び出しごとの 3 語と終わりの 0 と入口、その後ろに `load` の名前で、各呼び出しのセレクタはその名前を指す。
    #[test]
    fn the_table_reads_back(at in 0_u64..1 << 40, calls in proptest::collection::vec((any::<u64>(), any::<u64>()), 0..6), entry: u64) {
        let calls: Vec<Loading> = calls.into_iter().map(|(class, imp)| Loading { class: class | 1, imp }).collect();
        let table = startup_table(Startup { table: at, entry }, &calls);
        let (words, name) = table.as_chunks::<8>();
        let words: Vec<u64> = words.iter().map(|word| u64::from_le_bytes(*word)).collect();
        // 名前の前は全て 8 バイトの語
        prop_assert_eq!(name, b"load\0".as_slice());
        let name_at = at.checked_add(u64::try_from(words.len()).unwrap().checked_mul(8).unwrap()).unwrap();
        let mut wanted = Vec::new();
        for call in &calls {
            wanted.extend([call.class, name_at, call.imp]);
        }
        wanted.extend([0, entry]);
        prop_assert_eq!(words, wanted);
    }
}
