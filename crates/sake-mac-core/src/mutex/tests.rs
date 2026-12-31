use proptest::prelude::*;

use super::{BUSY, DEADLOCK, Held, Kind, Mutex, NOT_OWNER, attributes, kind_of};

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Normal), Just(Kind::ErrorCheck), Just(Kind::Recursive)]
}

proptest! {
    /// 欄に書いた値は同じ値で読め、何も作っていない欄は読めない。
    #[test]
    fn what_is_written_reads_back(kind in kind(), owner in any::<u64>(), count in any::<u64>()) {
        let mutex = Mutex { kind, owner, count };
        prop_assert_eq!(Mutex::read(&mutex.written()), Some(mutex));
        prop_assert_eq!(kind_of(&attributes(kind)), Some(kind));
        prop_assert_eq!(Mutex::read(&[0; 32]), None);
        prop_assert_eq!(kind_of(&[0; 16]), None);
    }

    /// 二つのスレッドがどの順で掛けて解いても、持ち主は一つで、回数は持ち主の掛けた数から解いた数を引いた数。
    #[test]
    fn one_thread_holds_at_a_time(kind in kind(), steps in prop::collection::vec((1_u64..3, 0_u8..3), 0..40)) {
        let mut mutex = Mutex { kind, owner: 0, count: 0 };
        let mut held: Vec<u64> = Vec::new();
        for (me, step) in steps {
            let mine = held.last() == Some(&me);
            let free = held.is_empty();
            match step {
                0 | 1 => {
                    let expected = if free || (mine && kind == Kind::Recursive) {
                        None
                    } else if mine && kind == Kind::ErrorCheck {
                        Some(Held::Refused(DEADLOCK))
                    } else {
                        Some(Held::Wait)
                    };
                    let answer = if step == 0 { mutex.lock(me) } else { mutex.try_lock(me).map_err(Held::Refused) };
                    match answer {
                        Ok(next) => {
                            prop_assert_eq!(expected, None);
                            held.push(me);
                            mutex = next;
                        }
                        Err(refused) => prop_assert_eq!(Some(refused), expected.map(|refused| if step == 0 { refused } else { Held::Refused(BUSY) })),
                    }
                }
                _ => match mutex.unlock(me) {
                    Ok(next) => {
                        prop_assert!(mine || kind == Kind::Normal);
                        held.pop();
                        mutex = next;
                    }
                    Err(error) => {
                        prop_assert!(!mine && kind != Kind::Normal);
                        prop_assert_eq!(error, NOT_OWNER);
                    }
                },
            }
            prop_assert_eq!(usize::try_from(mutex.count).unwrap(), held.len());
            prop_assert_eq!(mutex.owner, held.last().copied().unwrap_or(0));
        }
    }
}
