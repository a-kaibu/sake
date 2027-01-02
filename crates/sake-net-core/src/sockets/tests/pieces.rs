//! 入れ物の並びを、つないだ一本のバイト列の模型と比べる。

use proptest::prelude::*;
use sake_winapi::guest::{Guest, Va};

use crate::address::calls::tests::{memory, process};
use crate::sockets::pieces::{Piece, Pieces, Report};
use sake_winapi::error::WinError;

/// 入れ物 `index` の番地。
fn at(index: usize) -> u32 {
    u32::try_from(index).map_or(0, |index| 0x1000_u32.wrapping_add(index.wrapping_mul(0x100)))
}

proptest! {
    /// 数の置き場があれば数を書いて旗を 0 にし、無ければ旗だけ 0 にして WSAEFAULT。入り切らない伝文は、置き場があれば WSAEMSGSIZE。
    #[test]
    fn a_report_writes_the_count_and_clears_the_flags(moved in any::<u32>(), counted in any::<bool>(), flagged in any::<bool>(), truncated in any::<bool>()) {
        let (count, flags) = (Va::new(if counted { 0x1000 } else { 0 }), Va::new(if flagged { 0x1010 } else { 0 }));
        let report = Report::Written { count, flags };
        let mut store = memory(0x1000, 0x20);
        let mut model = store.clone();
        let mut guest = Guest::new(&mut store, process());
        let answer = if truncated { report.truncated(&mut guest, moved) } else { report.finish(&mut guest, moved) };
        let answer = answer.map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        if flagged {
            model.extend((0x1010_u32..0x1014).map(|address| (address, 0)));
        }
        if counted {
            model.extend((0x1000_u32..).zip(moved.to_le_bytes()));
        }
        prop_assert_eq!(&store, &model);
        let error = match (counted, truncated) {
            (false, _) => WinError::WSA_FAULT,
            (true, true) => WinError::WSA_MESSAGE_SIZE,
            (true, false) => WinError::SUCCESS,
        };
        prop_assert_eq!(answer.error, Some(error));
        let returned = Report::Returned.finish(&mut Guest::new(&mut store, process()), moved).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(returned.value, moved);
    }

    /// `offset` から書いた中身は、並びをつないだバイト列の `offset` から先に現れ、他は変わらない。壊れた入れ物に当たるのは、
    /// 書く範囲がその入れ物に掛かるときだけ。
    #[test]
    fn bytes_are_scattered_in_order(
        lengths in proptest::collection::vec(0..8_u32, 0..5),
        offset in 0..20_u32,
        bytes in proptest::collection::vec(any::<u8>(), 0..24),
    ) {
        let pieces = Pieces::Many(lengths.iter().enumerate().map(|(index, &len)| Piece { at: Va::new(at(index)), len }).collect());
        let places: Vec<u32> = lengths.iter().enumerate().flat_map(|(index, &len)| (0..len).map(move |byte| at(index) | byte)).collect();
        prop_assert_eq!(usize::try_from(pieces.total()).ok(), Some(places.len()));
        let mut store = memory(0x1000, 0x500);
        pieces.scatter(&mut Guest::new(&mut store, process()), offset, &bytes).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let mut model = memory(0x1000, 0x500);
        let skipped = usize::try_from(offset).unwrap_or(usize::MAX);
        model.extend(places.iter().skip(skipped).copied().zip(bytes.iter().copied()));
        prop_assert_eq!(&store, &model);
        let gathered = pieces.gather(&mut Guest::new(&mut store, process())).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(gathered, places.iter().filter_map(|place| model.get(place).copied()).collect::<Vec<u8>>());
        let holed = Pieces::Many(vec![Piece { at: Va::new(at(0)), len: offset }, Piece { at: Va::new(0), len: 1 }]);
        prop_assert_eq!(holed.reaches_null(bytes.len()), bytes.len() > skipped);
    }
}
