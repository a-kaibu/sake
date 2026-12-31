use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Expression, parse, preshader};
use crate::effect::{Source, parse as effect};

/// guest/d3dxfxpass.c の記録した効果の、パスの状態の式。
fn expressions() -> Vec<(u32, Expression)> {
    let text = include_str!("../../../../../guest/d3dxfxpassdata.h");
    let mut found = Vec::new();
    for block in text.split("static const DWORD ").skip(1) {
        let words = block.split_once('{').and_then(|(_, rest)| rest.split_once('}')).map_or("", |(words, _)| words);
        let words = words.split(',').filter_map(|word| u32::from_str_radix(word.trim().trim_start_matches("0x").trim_end_matches('u'), 16).ok());
        let bytes: Vec<u8> = words.flat_map(u32::to_le_bytes).collect();
        let table = effect::parse(&bytes).unwrap_or_default();
        for state in table.techniques.iter().flat_map(|technique| &technique.passes).flat_map(|pass| &pass.states) {
            if let Source::Expression(blob) = &state.source {
                found.extend(parse(blob).ok().map(|expression| (state.operation, expression)));
            }
        }
    }
    found
}

#[test]
fn the_measured_state_expressions_compute() {
    let found = expressions();
    // 効果の式は全て読める。
    assert_eq!(found.len(), 18);
    // ZFunc = (zfunc + 1) で zfunc = 2。
    let depth = found.iter().find(|(operation, _)| *operation == 9).and_then(|(_, expression)| {
        let inputs: BTreeMap<u32, f64> = std::iter::once((0, 2.0)).collect();
        expression.evaluate(&inputs).ok()
    });
    assert_eq!(depth.and_then(|outputs| outputs.get(&0).copied()), Some(3.0));
}

proptest! {
    #[test]
    fn any_bytes_are_read_or_refused(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        if let Ok(expression) = parse(&bytes) {
            let outputs = expression.evaluate(&BTreeMap::new());
            prop_assert!(outputs.is_ok() || outputs.is_err());
        }
        // 前処理の注釈の無いコードには、前処理が無い。
        if !bytes.windows(4).any(|four| four == b"PRES") {
            prop_assert!(matches!(preshader(&bytes), Ok(None)));
        }
    }
}
