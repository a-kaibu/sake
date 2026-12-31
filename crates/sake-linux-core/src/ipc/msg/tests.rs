//! 伝文の列の性質。

use std::cmp::Ordering;

use proptest::prelude::*;
use sake_num::len64;

use super::*;

const BY: Last = Last { process: 5, time: 9 };

fn queue(kinds: &[i64]) -> Queue {
    let mut queue = Queue::new(1);
    for &kind in kinds {
        queue.send(Message { kind, text: vec![0; 3] }, BY);
    }
    queue
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 型の指し方の通りの伝文を受け取り、数と長さはその分だけ減る。
    #[test]
    fn selections_follow_the_type(kinds in prop::collection::vec(1_i64..6, 0..10), wanted in -6_i64..6, except: bool) {
        let flags = if except { 0o20000 } else { 0 };
        let selection = Selection::requested(wanted, flags).unwrap();
        let expected = match wanted.cmp(&0) {
            Ordering::Equal => (!kinds.is_empty()).then_some(0),
            Ordering::Less => {
                let least = kinds.iter().copied().filter(|&kind| kind <= wanted.saturating_neg()).min();
                least.and_then(|least| kinds.iter().position(|&kind| kind == least))
            }
            Ordering::Greater => kinds.iter().position(|&kind| (kind == wanted) != except),
        };
        prop_assert_eq!(kinds.iter().any(|&kind| selection.takes(kind)), expected.is_some());
        prop_assert!(!Selection::Copy(wanted).takes(1));
        let mut held = queue(&kinds);
        prop_assert_eq!(held.receive(selection, 2, false, BY), if expected.is_some() { Err(Errno::ArgumentsTooLong) } else { Ok(None) });
        let got = held.receive(selection, 2, true, BY).unwrap();
        prop_assert_eq!(got.as_ref().map(|message| message.kind), expected.map(|at| kinds[at]));
        let left = kinds.len().saturating_sub(usize::from(expected.is_some()));
        prop_assert_eq!((held.count(), held.bytes()), (left, len64(left).saturating_mul(3)));
        prop_assert_eq!(Selection::requested(wanted, 0o40000), Err(Errno::Invalid));
        prop_assert_eq!(Selection::requested(wanted, 0o40000 | NOWAIT), Ok(Selection::Copy(wanted)));
        let mut copied = queue(&kinds);
        let copy = copied.receive(Selection::Copy(wanted), 3, false, BY).unwrap();
        prop_assert_eq!(copy.is_some(), usize::try_from(wanted).is_ok_and(|at| at < kinds.len()));
        prop_assert_eq!(copied.count(), kinds.len());
    }

    /// 番号が負でなく、長さが上限までで、型が正の伝文だけを送れる。
    #[test]
    fn messages_are_checked_before_sending(queue: u32, length in 0_u64..9000, kind in -3_i64..3) {
        let allowed = queue.cast_signed() >= 0 && length <= 8192 && kind >= 1;
        prop_assert_eq!(sendable(queue, length, kind).map(len64), if allowed { Ok(length) } else { Err(Errno::Invalid) });
    }

    /// 長さの合計も伝文の数も、持てる長さを超えて足せない。
    #[test]
    fn a_queue_holds_up_to_its_capacity(lengths in prop::collection::vec(0_usize..9, 0..30), capacity in 0_u64..20) {
        let mut queue = Queue::new(1);
        queue.capacity = capacity;
        for length in lengths {
            let fits = queue.fits(length);
            prop_assert_eq!(fits, queue.bytes().saturating_add(len64(length)) <= capacity && len64(queue.count()) < capacity);
            if fits {
                queue.send(Message { kind: 1, text: vec![0; length] }, BY);
                prop_assert_eq!(queue.sent, BY);
            }
            prop_assert!(queue.bytes() <= capacity && len64(queue.count()) <= capacity);
        }
    }
}
