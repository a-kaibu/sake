use super::Slot;
use crate::effect::{Parameter, Table};

fn leaf(class: u32, kind: u32, rows: u32, columns: u32, at: u32) -> Parameter {
    Parameter { class, kind, rows, columns, at, ..Parameter::default() }
}

#[test]
fn words_are_each_value_once() {
    // float3x3 と bool3 を欄に持つ構造体。
    let structure = Parameter { class: 5, children: vec![1, 2], ..Parameter::default() };
    let table = Table { parameters: vec![structure, leaf(2, 3, 3, 3, 0), leaf(1, 1, 1, 3, 9)], ..Table::default() };
    let layout = table.raw_layout(0).unwrap_or_default();
    assert_eq!(layout.len(), 20);
    // 行列は列ごとに 4 語 (行 1 列 0 の値は 1 語目)。
    assert_eq!(layout.get(1), Some(&Some(Slot { word: 3, boolean: false })));
    assert_eq!(layout.get(16), Some(&Some(Slot { word: 9, boolean: true })));
    assert_eq!(layout.get(19), Some(&None));
    let mut words: Vec<u32> = layout.iter().flatten().map(|slot| slot.word).collect();
    words.sort_unstable();
    assert_eq!(words, (0..12).collect::<Vec<_>>());
}
