//! ハンドルの表を、開いた順の列の模型と突き合わせる。

use proptest::prelude::*;

use super::{INVALID_HANDLE, INVALID_PARAMETER, Kind, NOT_SUPPORTED, Providers, SUCCESS, open_status};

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

/// 提供者の名前。
const PROVIDER: &str = "Microsoft Primitive Provider";

/// 名前: 無いか、空か、`text` の大文字と小文字を選び直したものか、`text` に一文字足したものか、他の文字の並び。
fn name(text: &'static str) -> impl Strategy<Value = Option<String>> {
    let cased = proptest::collection::vec(any::<bool>(), text.len()).prop_map(move |upper| {
        text.chars().zip(upper).map(|(letter, upper)| if upper { letter.to_ascii_uppercase() } else { letter.to_ascii_lowercase() }).collect::<String>()
    });
    prop_oneof![1 => Just(None), 1 => Just(Some(String::new())), 3 => Just(Some(text.to_owned())), 3 => cased.prop_map(Some), 1 => Just(Some(format!("{text}x"))), 1 => "\\PC{1,30}".prop_map(Some)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 開く答えは、引数の誤り、名前の大文字と小文字、提供者の順に決まる。測っていない名前には答えない。
    #[test]
    fn opening_checks_the_arguments_then_the_names(algorithm in name("RNG"), provider in name(PROVIDER), flags in prop_oneof![4 => Just(0u32), 1 => any::<u32>()], has_out in prop::bool::weighted(0.8)) {
        let units = |name: &Option<String>| name.as_ref().map(|name| name.encode_utf16().collect::<Vec<u16>>());
        let answer = open_status(units(&algorithm).as_deref(), units(&provider).as_deref(), flags, has_out);
        let known = provider.as_deref().is_none_or(|name| name.is_empty() || name.eq_ignore_ascii_case(PROVIDER));
        let wanted = match algorithm.as_deref() {
            None | Some("") => Some(INVALID_PARAMETER),
            Some(_) if flags != 0 || !has_out => Some(INVALID_PARAMETER),
            Some("RNG") => known.then_some(SUCCESS),
            Some(name) => name.eq_ignore_ascii_case("RNG").then_some(NOT_SUPPORTED),
        };
        prop_assert_eq!(answer, wanted);
    }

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
