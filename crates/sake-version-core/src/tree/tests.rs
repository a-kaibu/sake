//! 版の情報の木の読み取りの性質。Windows 実機との照合は sake の guest/krkrpaths.c の縦断試験。

use proptest::prelude::*;

use super::{Value, align4, ansi_text, compares, find, node_len};

/// 試験の木の節。
#[derive(Clone, Debug)]
struct Model {
    key: String,
    value: Vec<u8>,
    text: bool,
    children: Vec<Model>,
}

fn word(out: &mut Vec<u8>, value: usize) {
    out.extend(u16::try_from(value).unwrap_or(u16::MAX).to_le_bytes());
}

fn pad(out: &mut Vec<u8>) {
    out.resize(align4(out.len()).unwrap_or(0), 0);
}

/// 節を木の末尾に足し、値の位置を道筋ごとに `found` へ記録する。
fn write(out: &mut Vec<u8>, model: &Model, path: &str, found: &mut Vec<(String, usize, u16, bool)>) {
    pad(out);
    let start = out.len();
    word(out, 0);
    let count = if model.text { model.value.len() / 2 } else { model.value.len() };
    word(out, count);
    word(out, usize::from(model.text));
    for unit in model.key.encode_utf16().chain([0]) {
        out.extend(unit.to_le_bytes());
    }
    pad(out);
    found.push((path.to_owned(), out.len(), u16::try_from(count).unwrap_or(0), model.text));
    out.extend_from_slice(&model.value);
    for child in &model.children {
        write(out, child, &format!("{path}\\{}", child.key), found);
    }
    let length = out.len().saturating_sub(start);
    let bytes = u16::try_from(length).unwrap_or(u16::MAX).to_le_bytes();
    out.splice(start..start.saturating_add(2), bytes);
}

fn leaf() -> impl Strategy<Value = Model> {
    ("[A-Za-z0-9]{1,6}", proptest::collection::vec(1u8..0x7F, 0..6), any::<bool>()).prop_map(|(key, bytes, text)| {
        let value = if text { bytes.iter().flat_map(|byte| [*byte, 0]).chain([0, 0]).collect() } else { bytes };
        Model { key, value, text, children: Vec::new() }
    })
}

fn model() -> impl Strategy<Value = Model> {
    leaf().prop_recursive(3, 16, 3, |inner| {
        (leaf(), proptest::collection::vec(inner, 0..3)).prop_map(|(mut node, children)| {
            node.children = children;
            node
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの節も、名前の道筋 (大文字と小文字を区別しない) で、その値の位置と長さが見つかる。兄弟で同じ名前は最初のもの。
    #[test]
    fn every_node_is_found_by_its_path(mut root in model()) {
        unique(&mut root);
        let mut tree = Vec::new();
        let mut found = Vec::new();
        write(&mut tree, &root, "", &mut found);
        prop_assert_eq!(node_len(&tree), Some(tree.len()));
        for (path, at, len, text) in found {
            let value = Value { at, len, text };
            prop_assert_eq!(find(&tree, path.as_bytes()), Ok(Some(value)));
            prop_assert_eq!(find(&tree, path.to_ascii_uppercase().as_bytes()), Ok(Some(value)));
            prop_assert_eq!(compares(&tree, path.as_bytes()), !root.children.is_empty() && !path.is_empty());
            if text && len > 0 {
                prop_assert!(ansi_text(&tree, value).is_some_and(|text| text.ends_with(&[0]) && text.len() == usize::from(len)));
            }
        }
        prop_assert_eq!(find(&tree, b"\\no-such-name"), Ok(None));
    }

    /// どんなバイトでも、落ちずに値か「壊れた木」を返し、見つけた値は木の中にある。
    #[test]
    fn any_bytes_are_answered(bytes in proptest::collection::vec(any::<u8>(), 0..64), path in "[\\\\a-c]{0,6}") {
        if let Ok(Some(found)) = find(&bytes, path.as_bytes()) {
            let size = if found.text { usize::from(found.len).saturating_mul(2) } else { usize::from(found.len) };
            prop_assert!(found.at.saturating_add(size) <= bytes.len());
        }
        // 根に子があるときは、名前を持つ道筋を比べる。
        prop_assert!(!compares(&bytes, b"\\"));
    }
}

/// 兄弟の名前を大文字と小文字を無視して重ならないようにする。
fn unique(model: &mut Model) {
    for (number, child) in model.children.iter_mut().enumerate() {
        child.key = format!("{}{number}", child.key);
        unique(child);
    }
}

/// guest/krkrpaths.golden の GetFileVersionInfoA の資源の部分 (bytes.* の行を len まで)。
pub(crate) fn measured_tree() -> Vec<u8> {
    let golden = include_str!("../../../../guest/krkrpaths.golden");
    let mut bytes = Vec::new();
    for line in golden.lines() {
        let Some(line) = line.trim_end().strip_prefix("bytes.") else { continue };
        let hex = line.split(' ').nth(1).unwrap_or_default();
        for pair in hex.as_bytes().as_chunks::<2>().0 {
            let digits = core::str::from_utf8(pair).unwrap_or_default();
            bytes.push(u8::from_str_radix(digits, 16).unwrap_or(0));
        }
    }
    let len = node_len(&bytes).unwrap_or(0);
    bytes.truncate(len);
    bytes
}

#[test]
fn the_measured_tree_answers_the_measured_queries() {
    let tree = measured_tree();
    assert_eq!(tree.len(), 0x138);
    assert_eq!(find(&tree, b"\\"), Ok(Some(Value { at: 0x28, len: 0x34, text: false })));
    assert_eq!(find(&tree, b"\\VarFileInfo\\Translation"), Ok(Some(Value { at: 0x134, len: 4, text: false })));
    let version = find(&tree, b"\\StringFileInfo\\041104b0\\FileVersion");
    assert_eq!(version, Ok(Some(Value { at: 0xb8, len: 8, text: true })));
    assert_eq!(version.ok().flatten().and_then(|found| ansi_text(&tree, found)), Some(b"1.2.3.4\0".to_vec()));
    assert_eq!(find(&tree, b"\\StringFileInfo\\041104b0\\Missing"), Ok(None));
    assert_eq!(align4(5), Some(8));
}

proptest! {
    /// 小さい入れ物へ切り詰めた木 (guest/verroom.golden): 根の固定情報は 92 から、子はその全体が残れば見つかる。
    #[test]
    fn a_cut_tree_has_no_cut_nodes(quarter in 11_usize..=78) {
        let length = quarter.saturating_mul(4);
        let mut tree = measured_tree();
        tree.truncate(length);
        tree.splice(..2, u16::try_from(length).expect("小さい").to_le_bytes());
        prop_assert_eq!(find(&tree, b"\\").map(|found| found.is_some()), Ok(length >= 92));
        prop_assert_eq!(find(&tree, b"\\StringFileInfo\\041104b0\\ProductName").map(|found| found.is_some()), Ok(length >= 0xf2));
        prop_assert_eq!(find(&tree, b"\\VarFileInfo\\Translation").map(|found| found.is_some()), Ok(length >= 0x138));
    }
}
