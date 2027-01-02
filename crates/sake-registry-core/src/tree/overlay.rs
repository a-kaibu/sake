//! 二つのキーを重ねた一つのキー (HKEY_CLASSES_ROOT の見え方)。子と値は大文字にした名前の順で、同じ名前は上の側を使う
//! (guest/regclasses.golden の order.*)。

#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;

use super::held::{Children, Values};
use super::{Known, Node, Value, folded};

impl Values {
    /// 下の側 `under` に上の側 `over` を重ねた値。大文字にした名前の順で、同じ名前は `over` の値。
    ///
    /// # 契約
    /// - 後: 両方の名前の和を一つずつ、大文字にした名前の順に持つ @test(the_overlay_matches_a_sorted_map)
    pub(super) fn overlaid(over: &Values, under: &Values) -> Values {
        let mut merged: BTreeMap<Vec<u16>, &Value> = BTreeMap::new();
        for value in under.each().chain(over.each()) {
            merged.insert(folded(&value.name), value);
        }
        let mut values = Values::default();
        for value in merged.into_values() {
            values.store(value.name.clone(), value.data.clone());
        }
        values
    }
}

impl Node {
    /// 下の側 `under` にこのキーを重ねたキー。どちらかの中身を全て知らなければ、全ては知らないキー。
    pub(crate) fn overlaid(&self, under: &Node) -> Node {
        let known = if self.known == Known::All && under.known == Known::All { Known::All } else { Known::Partial };
        Node {
            known,
            children: Children::overlaid(&self.children, &under.children),
            values: Values::overlaid(&self.values, &under.values),
            absent: Vec::new(),
            missing: Vec::new(),
            ..self.clone()
        }
    }
}
