//! 続きを合わせる計算の性質。

use kome::{HostError, IoOutcome};
use proptest::prelude::*;

use super::{Ended, Flow, Joined, Step};

/// 運んだ量 `bytes` の完了。
fn done(flow: Flow, bytes: &[u8]) -> Option<Ended> {
    let data = match flow {
        Flow::Read => bytes.to_vec(),
        Flow::Write => Vec::new(),
    };
    Some(Ended { outcome: IoOutcome::Done { transferred: u64::try_from(bytes.len()).ok()? }, data })
}

/// どの続きも進む (空でない) 列。
fn pieces() -> impl Strategy<Value = Vec<Vec<u8>>> {
    prop::collection::vec(prop::collection::vec(any::<u8>(), 1..9), 0..9)
}

/// 続きの終わり方。
fn ending() -> impl Strategy<Value = Option<IoOutcome>> {
    prop_oneof![
        Just(None),
        Just(Some(IoOutcome::Done { transferred: 0 })),
        Just(Some(IoOutcome::Failed { error: HostError::new(5), transferred: 0 })),
        Just(Some(IoOutcome::Cancelled { transferred: 0 })),
    ]
}

proptest! {
    /// どう分けても、合わせた答えは分けなかった転送の答えと同じで、終わり方は最後の続きのもの。
    #[test]
    fn joining_the_pieces_is_the_whole_transfer(
        pieces in pieces(),
        ending in ending(),
        flow in prop_oneof![Just(Flow::Read), Just(Flow::Write)],
    ) {
        let mut joined = Joined::new(flow);
        let mut whole = Vec::new();
        prop_assert_eq!(joined.moved(), 0);
        for piece in &pieces {
            whole.extend_from_slice(piece);
            let Some(Step::More(next)) = joined.join(&done(flow, piece).unwrap()) else {
                return Err(TestCaseError::fail("進んだ続きで終わった"));
            };
            joined = next;
            prop_assert_eq!(joined.moved(), u64::try_from(whole.len()).unwrap());
        }
        let complete = done(flow, &whole).unwrap();
        let moved = joined.moved();
        let ended = match ending {
            None => joined.end(),
            Some(outcome) => {
                let Some(Step::Last(ended)) = joined.join(&Ended { outcome, data: Vec::new() }) else {
                    return Err(TestCaseError::fail("進まない続きで終わらなかった"));
                };
                ended
            }
        };
        prop_assert_eq!(&ended.data, &complete.data);
        prop_assert_eq!(ended.outcome, match ending {
            None | Some(IoOutcome::Done { .. }) => complete.outcome,
            Some(IoOutcome::Failed { error, .. }) => IoOutcome::Failed { error, transferred: moved },
            Some(IoOutcome::Cancelled { .. }) => IoOutcome::Cancelled { transferred: moved },
        });
    }

    /// 名乗った量より短い内容、内容を持つ書き込みの終端、u64 を超える和は合わせない。
    #[test]
    fn a_piece_that_does_not_fit_is_refused(piece in prop::collection::vec(any::<u8>(), 1..9)) {
        let len = u64::try_from(piece.len()).unwrap();
        let named = |transferred, data: &[u8]| Ended { outcome: IoOutcome::Done { transferred }, data: data.to_vec() };
        prop_assert_eq!(Joined::new(Flow::Read).join(&named(len.saturating_add(1), &piece)), None);
        prop_assert_eq!(Joined::new(Flow::Write).join(&named(len, &piece)), None);
        let Some(Step::More(full)) = Joined::new(Flow::Write).join(&named(u64::MAX, &[])) else {
            return Err(TestCaseError::fail("進んだ続きで終わった"));
        };
        prop_assert_eq!(full.clone().join(&named(len, &[])), None);
        prop_assert_eq!(full.join(&Ended { outcome: IoOutcome::Cancelled { transferred: len }, data: Vec::new() }), None);
    }
}
