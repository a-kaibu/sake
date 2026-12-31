use super::parse;
use crate::effect::{Source, Table};

/// guest/d3dxfxpass.c の記録した効果 `name`。
fn measured(name: &str) -> Table {
    let text = include_str!("../../../../../guest/d3dxfxpassdata.h");
    let block = text.split("static const DWORD ").find(|block| block.starts_with(name)).and_then(|block| block.split_once('{')).and_then(|(_, rest)| rest.split_once('}'));
    let words = block.map_or("", |(words, _)| words).split(',').filter_map(|word| u32::from_str_radix(word.trim().trim_start_matches("0x").trim_end_matches('u'), 16).ok());
    let bytes: Vec<u8> = words.flat_map(u32::to_le_bytes).collect();
    parse(&bytes).unwrap_or_default()
}

#[test]
fn pass_and_sampler_states_keep_their_order_and_sources() {
    let table = measured("PASS_STATES");
    let states = table.techniques.first().and_then(|technique| technique.passes.first()).map(|pass| pass.states.clone()).unwrap_or_default();
    let operations: Vec<u32> = states.iter().map(|state| state.operation).collect();
    assert_eq!(operations, [0, 1, 13, 6, 7, 18, 16, 9, 27, 73, 178, 164, 103, 105, 116, 166, 112]);
    let expressions: Vec<u32> = states.iter().filter(|state| matches!(state.source, Source::Expression(_))).map(|state| state.operation).collect();
    assert_eq!(expressions, [18, 9, 27]);
    let sampler = table.parameters.iter().find(|parameter| !parameter.states.is_empty());
    let sampled: Vec<u32> = sampler.map(|parameter| parameter.states.iter().map(|state| state.operation).collect()).unwrap_or_default();
    assert_eq!(sampled, [164, 170, 169, 165, 174, 168, 172]);
}
