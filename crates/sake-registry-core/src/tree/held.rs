//! キーの持つ値と子のキー。RegQueryInfoKey の「最大の長さ」を、中身と一緒に持つ。
//!
//! 実機の最大の長さは、今ある中で最大の長さではなく、空でなかった間に一度でも持った最大の長さ (guest/regmax.golden)。縮めても消しても下がらず、
//! 一つも無くなると 0 に戻る。欄はこのモジュールの外から書けないので、最大を数えずに中身を変える道は無い。

#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::key::KeyId;
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::{Data, Value, folded};
use crate::answers::wide_len;
use crate::class::Class;

/// キーの値 (作った順)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Values {
    list: Vec<Value>,
    longest_name: usize,
    longest_data: usize,
}

impl Values {
    /// 値を並び順に。
    pub(crate) fn each(&self) -> impl Iterator<Item = &Value> {
        self.list.iter()
    }

    /// 値の数。
    pub(crate) const fn len(&self) -> usize {
        self.list.len()
    }

    /// 値が一つも無いか。
    pub(crate) const fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// `index` 番目の値。
    pub(crate) fn get(&self, index: usize) -> Option<&Value> {
        self.list.get(index)
    }

    /// 値の名前の長さの最大 (UTF-16 の単位)。
    pub(crate) const fn longest_name(&self) -> usize {
        self.longest_name
    }

    /// 値の中身の大きさの最大 (文字列は 0 で終わらせた UTF-16 のバイト)。
    pub(crate) const fn longest_data(&self) -> usize {
        self.longest_data
    }

    /// 名前の値の添字 (大文字と小文字を区別しない)。
    pub(crate) fn position(&self, name: &[u16]) -> Option<usize> {
        let wanted = folded(name);
        self.list.iter().position(|value| folded(&value.name) == wanted)
    }

    /// 名前 `name` の値を `data` にする。無ければ後ろに足す。
    ///
    /// # 契約
    /// - 後: 大文字と小文字だけが違う名前の値があれば、その名前と並びのまま中身を替える @test(values_are_found_by_any_case)
    pub(crate) fn store(&mut self, name: Vec<u16>, data: Data) {
        self.longest_data = self.longest_data.max(wide_len(&data));
        if let Some(value) = self.position(&name).and_then(|at| self.list.get_mut(at)) {
            value.data = data;
        } else {
            self.longest_name = self.longest_name.max(name.len());
            self.list.push(Value { name, data });
        }
    }

    /// 名前 `name` の値を除く。在ったか。
    ///
    /// # 契約
    /// - 後: 大文字と小文字だけが違う名前の値を一つ除き、残りの並びは変えない @test(values_are_found_by_any_case)
    pub(crate) fn forget(&mut self, name: &[u16]) -> bool {
        let at = self.position(name);
        if let Some(at) = at {
            self.list.remove(at);
        }
        if self.list.is_empty() {
            self.clear();
        }
        at.is_some()
    }

    /// 値を全て除く。
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// キーの子 (大文字にした名前から引く。並びもこの順)。
#[derive(Clone, Debug, Default, Save)]
pub(crate) struct Children {
    map: BTreeMap<Vec<u16>, KeyId>,
    longest_name: usize,
    longest_class: usize,
}

impl Children {
    /// 名前 `name` の子 (大文字と小文字を区別しない)。
    pub(crate) fn get(&self, name: &[u16]) -> Option<KeyId> {
        self.map.get(&folded(name)).copied()
    }

    /// 子を名前の順に並べたもの。
    pub(crate) fn ids(&self) -> impl Iterator<Item = KeyId> + '_ {
        self.map.values().copied()
    }

    /// 子の数。
    pub(crate) fn len(&self) -> usize {
        self.map.len()
    }

    /// 子が一つも無いか。
    pub(crate) const fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// 子の名前の長さの最大 (UTF-16 の単位)。
    pub(crate) const fn longest_name(&self) -> usize {
        self.longest_name
    }

    /// 子のクラスの長さの最大 (UTF-16 の単位)。
    pub(crate) const fn longest_class(&self) -> usize {
        self.longest_class
    }

    /// 名前 `name` の子を `id` にする。子のクラスは `class`。
    pub(crate) fn insert(&mut self, name: &[u16], id: KeyId, class: &Class) {
        self.longest_class = self.longest_class.max(class.units().len());
        self.longest_name = self.longest_name.max(name.len());
        self.map.insert(folded(name), id);
    }

    /// 下の側 `under` に上の側 `over` を重ねた子 (同じ名前は `over` の子)。最大の長さはどちらの側のものも引き継ぐ。
    pub(super) fn overlaid(over: &Children, under: &Children) -> Children {
        let mut map = under.map.clone();
        for (name, id) in &over.map {
            map.insert(name.clone(), *id);
        }
        Children { map, longest_name: over.longest_name.max(under.longest_name), longest_class: over.longest_class.max(under.longest_class) }
    }

    /// 名前 `name` の子を除く。
    pub(crate) fn forget(&mut self, name: &[u16]) {
        self.map.remove(&folded(name));
        if self.map.is_empty() {
            self.longest_name = 0;
            self.longest_class = 0;
        }
    }
}
