use proptest::prelude::*;

use super::*;
use super::objref::{REGISTERED, table_marshal};

const UNKNOWN_FACE: [u8; 16] = [0; 16];

#[derive(Clone, Copy, Debug)]
enum Step {
    Export(u32, u8),
    Consume(u64, bool),
    Release(u64),
    End,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (1u32..4, 0u8..3).prop_map(|(identity, face)| Step::Export(identity, face)),
        (0u64..8, any::<bool>()).prop_map(|(stub, table)| Step::Consume(stub, table)),
        (0u64..8).prop_map(Step::Release),
        Just(Step::End),
    ]
}

/// 口の番号から、口のポインタ (0 は IUnknown だけの受け渡し)。
fn face(identity: u32, number: u8) -> Option<Face> {
    let mut iid = UNKNOWN_FACE;
    if let Some(first) = iid.first_mut() {
        *first = number;
    }
    (number != 0).then(|| Face { iid, pointer: identity.saturating_mul(100).saturating_add(u32::from(number)) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 呼ぶ人が取った参照は、控えに持つか、余りか返す参照として、必ず一度だけ戻る。
    #[test]
    fn a_history_returns_every_reference(steps in prop::collection::vec(step(), 0..32)) {
        let mut table = Marshals::default();
        let mut held: std::collections::BTreeMap<u32, i64> = std::collections::BTreeMap::new();
        let take = |held: &mut std::collections::BTreeMap<u32, i64>, pointer: u32, by: i64| {
            let count = held.entry(pointer).or_insert(0);
            *count = count.saturating_add(by);
        };
        let release = |held: &mut std::collections::BTreeMap<u32, i64>, pointers: Vec<u32>| {
            for pointer in pointers {
                let count = held.entry(pointer).or_insert(0);
                *count = count.saturating_sub(1);
            }
        };
        for step in steps {
            match step {
                Step::Export(identity, number) => {
                    let face = face(identity, number);
                    take(&mut held, identity, 1);
                    if let Some(face) = face {
                        take(&mut held, face.pointer, 1);
                        if !table.has_face(Home::Multi, identity, face.iid) {
                            take(&mut held, face.pointer, 1);
                        }
                    }
                    let done = table.export(Export { home: Home::Multi, identity, face });
                    prop_assert!(table.stub(done.stub).is_some_and(|stub| stub.identity == identity));
                    release(&mut held, done.spare);
                }
                Step::Consume(stub, table_flag) => {
                    let before = table.clone();
                    let gone = table.consume(Mark { stub, table: table_flag });
                    if table_flag {
                        prop_assert!(before == table);
                    }
                    release(&mut held, gone);
                }
                Step::Release(stub) => {
                    let gone = table.release(stub);
                    release(&mut held, gone);
                }
                Step::End => {
                    let gone = table.end(Home::Multi);
                    release(&mut held, gone);
                    prop_assert!((0..16).all(|stub| table.stub(stub).is_none()));
                }
            }
            // 持つ参照は、控えの参照と一致する。
            let mut expected: std::collections::BTreeMap<u32, i64> = std::collections::BTreeMap::new();
            for id in 0..64 {
                if let Some(stub) = table.stub(id) {
                    for pointer in stub.clone().references() {
                        take(&mut expected, pointer, 1);
                    }
                }
            }
            for (pointer, count) in &held {
                prop_assert_eq!(*count, expected.get(pointer).copied().unwrap_or(0));
            }
        }
    }

    #[test]
    fn objref_round_trip(stub: u64, flags in 0u32..6, iid: [u8; 16]) {
        let bytes = Objref { iid, flags, stub }.bytes();
        prop_assert_eq!(bytes.len(), OBJREF);
        prop_assert!(Objref::is_standard(&bytes));
        prop_assert_eq!(Objref::parse(&bytes), Some(Mark { stub, table: table_marshal(flags) }));
    }

    #[test]
    fn known_proxies(number: u32, tail: [u8; 12]) {
        let [a, b, c, d] = number.to_le_bytes();
        let ole = [a, b, c, d, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
        prop_assert_eq!(proxy(ole) == Proxy::Registered, REGISTERED.contains(&number));
        let mut other = ole;
        for (to, from) in other.iter_mut().skip(4).zip(tail) {
            *to = from;
        }
        if other != ole {
            prop_assert_eq!(proxy(other), Proxy::Missing);
        }
    }
}
