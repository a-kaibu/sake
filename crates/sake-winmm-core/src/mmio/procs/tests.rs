//! 手続きの表と名前の拡張子の性質。

use proptest::prelude::*;

use super::{Installation, Procedures, extension};
use crate::mmio::want::Call;

proptest! {
    /// 拡張子は最後の `+` の前の、最後の `.` の後の 1 から 4 バイト。
    #[test]
    fn prop_extensions_come_from_before_the_last_plus(name in proptest::collection::vec(prop_oneof![Just(b'+'), Just(b'.'), Just(b'a')], 0..12)) {
        let outer = name.iter().rposition(|byte| *byte == b'+').map(|plus| &name[..plus]);
        let want = outer.and_then(|outer| outer.iter().rposition(|byte| *byte == b'.').and_then(|dot| outer.get(dot..)?.get(1..)));
        prop_assert_eq!(extension(&name), want.filter(|found| (1..=4).contains(&found.len())));
    }

    /// 関数の名前は mmio の関数の名前。
    #[test]
    fn prop_calls_are_named_after_mmio_functions(first: u32, second: u32, third: u32, named: bool) {
        let calls = [
            Call::Open { named },
            Call::Close { flags: first },
            Call::Read { to: first, count: second },
            Call::Write { from: first, count: second },
            Call::Seek { offset: first, origin: second },
            Call::Flush { flags: first },
            Call::SetBuffer { buffer: first, size: second },
            Call::Advance { given: None, flags: first },
            Call::CreateChunk { at: first, flags: second },
            Call::Send { message: first, first: u64::from(second), second: u64::from(third) },
        ];
        let names: Vec<&str> = calls.into_iter().map(Call::api).collect();
        prop_assert_eq!(names, ["mmioOpenA", "mmioClose", "mmioRead", "mmioWrite", "mmioSeek", "mmioFlush", "mmioSetBuffer", "mmioAdvance", "mmioCreateChunk", "mmioSendMessage"]);
    }
}

#[test]
fn the_newest_procedure_of_a_code_wins() {
    let mut procedures = Procedures::default();
    procedures.install(Installation { code: 1, procedure: 10 });
    procedures.install(Installation { code: 2, procedure: 20 });
    procedures.install(Installation { code: 1, procedure: 11 });
    assert_eq!(procedures.find(1), Some(11));
    assert_eq!(procedures.remove(1), Some(11));
    assert_eq!(procedures.find(1), Some(10));
    assert_eq!(procedures.remove(1), Some(10));
    assert_eq!(procedures.remove(1), None);
    assert_eq!(procedures.find(2), Some(20));
}
