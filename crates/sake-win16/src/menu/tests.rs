//! メニューの雛形の変換の性質。

use proptest::prelude::*;

use super::{Widen, widened};

/// 項目: 番号を持つ項目か、下の段を持つ項目。
#[derive(Clone, Debug)]
enum Node {
    Item { flags: u16, id: u16, text: Vec<u8> },
    Popup { flags: u16, text: Vec<u8>, below: Vec<Node> },
}

/// 一つの段を、文字列を `write` で書いて雛形にする。
fn level(nodes: &[Node], out: &mut Vec<u8>, write: &dyn Fn(&[u8], &mut Vec<u8>)) {
    for (at, node) in nodes.iter().enumerate() {
        let last = if at.wrapping_add(1) == nodes.len() { super::LAST } else { 0 };
        match node {
            Node::Item { flags, id, text } => {
                out.extend((flags | last).to_le_bytes());
                out.extend(id.to_le_bytes());
                write(text, out);
            }
            Node::Popup { flags, text, below } => {
                out.extend((flags | last | super::POPUP).to_le_bytes());
                write(text, out);
                level(below, out, write);
            }
        }
    }
}

fn narrow(text: &[u8], out: &mut Vec<u8>) {
    out.extend(text);
    out.push(0);
}

fn wide(text: &[u8], out: &mut Vec<u8>) {
    out.extend(text.iter().map(|byte| u16::from(*byte)).chain([0]).flat_map(u16::to_le_bytes));
}

/// バイトの値をそのまま符号にする。
struct Latin;

impl Widen for Latin {
    fn widen(&self, text: &[u8]) -> Option<Vec<u16>> {
        Some(text.iter().map(|byte| u16::from(*byte)).collect())
    }
}

/// どの文字列も変えられない。
struct Unknown;

impl Widen for Unknown {
    fn widen(&self, _: &[u8]) -> Option<Vec<u16>> {
        None
    }
}

fn template(nodes: &[Node], write: &dyn Fn(&[u8], &mut Vec<u8>)) -> Vec<u8> {
    let mut out = vec![0; 4];
    level(nodes, &mut out, write);
    out
}

/// 旗の、段の終わりでもサブメニューでもないもの。
fn flags() -> impl Strategy<Value = u16> {
    any::<u16>().prop_map(|flags| flags & !(super::POPUP | super::LAST))
}

fn text() -> impl Strategy<Value = Vec<u8>> {
    proptest::collection::vec(1_u8.., 0..8)
}

fn nodes() -> impl Strategy<Value = Vec<Node>> {
    let leaf = (flags(), any::<u16>(), text()).prop_map(|(flags, id, text)| Node::Item { flags, id, text });
    let node = leaf.prop_recursive(3, 24, 4, |below| (flags(), text(), proptest::collection::vec(below, 1..4)).prop_map(|(flags, text, below)| Node::Popup { flags, text, below }));
    proptest::collection::vec(node, 1..5)
}

#[test]
fn a_menu_keeps_its_items() {
    let exit = Node::Item { flags: 0, id: 7, text: b"E&xit".to_vec() };
    let menu = [Node::Popup { flags: 0, text: b"&File".to_vec(), below: vec![exit] }];
    assert_eq!(widened(&template(&menu, &narrow), &Latin), Some(template(&menu, &wide)));
    // 頭の版が違うもの、途中で終わるもの、変えられない文字列。
    assert_eq!((widened(&[1, 0, 0, 0], &Latin), widened(&[0, 0, 0, 0, 0x80], &Latin), widened(&template(&menu, &narrow), &Unknown)), (None, None, None));
}

proptest! {
    #[test]
    fn menus_of_any_shape_are_widened(menu in nodes(), tail in proptest::collection::vec(any::<u8>(), 0..16), cut in any::<prop::sample::Index>()) {
        let mut thin = template(&menu, &narrow);
        let whole = thin.len();
        // 資源は区切りの大きさに揃えるので、後ろの詰め物は読まない。
        thin.extend(tail);
        prop_assert_eq!(widened(&thin, &Latin), Some(template(&menu, &wide)));
        // 途中で切れた雛形は断る。
        prop_assert_eq!(widened(&thin[..cut.index(whole)], &Latin), None);
    }
}
