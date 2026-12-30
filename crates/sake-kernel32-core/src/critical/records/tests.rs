//! 記録の置き場の使い方の性質: でたらめな取り方と返し方を、返した順の積みと使った数だけの単純な置き場と比べる。

use proptest::prelude::*;

use super::super::{Pool, RECORDS, Slot};
use super::{Critical, Records, Section, Stray};

/// 番地の幅ごとの置き場の形。
fn shapes() -> impl Strategy<Value = Pool> {
    prop_oneof![Just(Pool { links: 8, record_len: 32 }), Just(Pool { links: 16, record_len: 48 })]
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// 使っている記録を二度渡さず、返された記録は後のものから、無ければ次の新しい記録を渡す。
    #[test]
    fn records_are_handed_out_once_and_reused_last_first(shape in shapes(), pool in 0..1_u32 << 30, steps in prop::collection::vec(prop::option::of(any::<prop::sample::Index>()), 0..60)) {
        let mut records = Records::default();
        prop_assert_eq!(records.take(shape), None);
        prop_assert_eq!(records.give_back(shape, pool), Err(Stray));
        records.place(pool);
        prop_assert_eq!(records.pool(), Some(pool));
        let mut held: Vec<u32> = Vec::new();
        let mut returned: Vec<u32> = Vec::new();
        let mut fresh = (0..RECORDS).map(|slot| shape.record_at(Slot { pool, slot }));
        for step in steps {
            match step {
                Some(index) if !held.is_empty() => {
                    let address = held.swap_remove(index.index(held.len()));
                    prop_assert_eq!(records.give_back(shape, address), Ok(()));
                    returned.push(address);
                }
                Some(_) | None => {
                    let wanted = returned.pop().or_else(|| fresh.next().flatten());
                    let taken = records.take(shape);
                    prop_assert_eq!(taken, wanted);
                    prop_assert!(taken.is_some_and(|address| !held.contains(&address)));
                    held.extend(taken);
                }
            }
        }
    }

    /// 全て使うと断り、返すまで変わらない。
    #[test]
    fn a_full_pool_refuses_until_one_returns(shape in shapes(), pool in 0..1_u32 << 30, back in 0..RECORDS) {
        let mut records = Records::default();
        records.place(pool);
        let taken: Vec<u32> = (0..RECORDS).filter_map(|_| records.take(shape)).collect();
        prop_assert_eq!(taken.len(), sake_num::host_len(RECORDS));
        let full = records.clone();
        prop_assert_eq!(records.take(shape), None);
        prop_assert_eq!(&records, &full);
        let address = shape.record_at(Slot { pool, slot: back });
        prop_assert_eq!(address.map(|address| records.give_back(shape, address)), Some(Ok(())));
        prop_assert_eq!(records.take(shape), address);
        prop_assert_eq!(records.take(shape), None);
    }

    /// 待ったまま終わったスレッドは、待っていたセクションの数に一度だけ数える。
    #[test]
    fn a_thread_that_ends_while_waiting_is_remembered(cs in any::<u32>()) {
        let (mut kernel, process) = crate::testing::process();
        let made = kernel.create_thread(process, kome::Start::Ready);
        prop_assert!(made.is_ok());
        let Ok((thread, ..)) = made else { return Ok(()) };
        let mut critical = Critical::default();
        critical.sections.insert(cs, Section::default());
        critical.waiting.insert(thread, cs);
        critical.thread_ended(thread);
        critical.thread_ended(thread);
        prop_assert_eq!(critical.sections.get(&cs).map(|section| section.abandoned), Some(1));
    }
}
