//! ハンドルの表を、開いた順の列の模型と突き合わせる。

use proptest::prelude::*;

use super::{INVALID_HANDLE, Kind, Providers, SUCCESS};

/// 操作: 開くか、前に渡した番号 (多めに選ぶ) かそれ以外の値を閉じる。
#[derive(Debug, Clone, Copy)]
enum Op {
    Open,
    Close(usize),
    CloseValue(u32),
}

fn operations() -> impl Strategy<Value = Vec<Op>> {
    let op = prop_oneof![3 => Just(Op::Open), 3 => (0usize..8).prop_map(Op::Close), 1 => prop_oneof![Just(0u32), 0x00BC_0000u32..0x00BC_0100, any::<u32>()].prop_map(Op::CloseValue)];
    proptest::collection::vec(op, 0..40)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn table_matches_the_model(ops in operations()) {
        let mut table = Providers::default();
        // (ハンドル, 開いているか)
        let mut model: Vec<(u32, bool)> = Vec::new();
        for op in ops {
            let value = match op {
                Op::Open => {
                    let handle = table.open().ok_or_else(|| TestCaseError::fail("ハンドルが尽きた"))?;
                    prop_assert!(handle != 0 && !model.iter().any(|(issued, _)| *issued == handle));
                    model.push((handle, true));
                    continue;
                }
                Op::Close(at) => model.get(at).map_or(0, |(handle, _)| *handle),
                Op::CloseValue(value) => value,
            };
            let row = model.iter_mut().find(|(handle, _)| *handle == value);
            let kind = match &row {
                _ if value == 0 => Kind::Null,
                Some((_, true)) => Kind::Live,
                Some((_, false)) => Kind::Closed,
                None => Kind::Unknown,
            };
            prop_assert_eq!(table.kind(value), kind);
            let status = match kind {
                Kind::Unknown => None,
                Kind::Live => Some(SUCCESS),
                Kind::Null | Kind::Closed => Some(INVALID_HANDLE),
            };
            prop_assert_eq!(table.close(value), status);
            if let Some(row) = row {
                row.1 = false;
            }
        }
    }
}
