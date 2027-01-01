//! ウィンドウの性質 (property)。

use crate::atom::Atom;
use crate::wire::Order;

/// ウィンドウの性質の表。作った順の逆 (新しいものが先) に並ぶ (`ListProperties` が返す順)。値の置き換えでは順は変わらない。
#[derive(Clone, Debug, Default)]
pub(super) struct Properties(Vec<(Atom, Property)>);

impl Properties {
    pub(super) fn get(&self, name: Atom) -> Option<&Property> {
        self.0.iter().find(|(known, _)| *known == name).map(|(_, property)| property)
    }

    pub(super) fn insert(&mut self, name: Atom, property: Property) {
        match self.0.iter_mut().find(|(known, _)| *known == name) {
            Some((_, found)) => *found = property,
            None => self.0.insert(0, (name, property)),
        }
    }

    pub(super) fn remove(&mut self, name: Atom) -> Option<Property> {
        let at = self.0.iter().position(|(known, _)| *known == name)?;
        Some(self.0.remove(at).1)
    }

    /// `names` の順の `i` 番目の性質の値を、`shift` 個先の名前の性質に移す。名前の並びは変わらない。
    pub(super) fn rotate(&mut self, names: &[Atom], shift: usize) {
        let values: Vec<Option<Property>> = names.iter().map(|&name| self.get(name).cloned()).collect();
        for (at, value) in values.into_iter().enumerate() {
            let next = at.saturating_add(shift).checked_rem(names.len()).and_then(|next| names.get(next));
            if let (Some(&next), Some(value)) = (next, value) {
                self.insert(next, value);
            }
        }
    }

    pub(super) fn names(&self) -> impl ExactSizeIterator<Item = Atom> + '_ {
        self.0.iter().map(|(name, _)| *name)
    }
}

/// 値の一つの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Bytes,
    Words,
    Longs,
}

impl Format {
    pub(super) const fn new(bits: u8) -> Option<Format> {
        match bits {
            8 => Some(Format::Bytes),
            16 => Some(Format::Words),
            32 => Some(Format::Longs),
            _ => None,
        }
    }

    pub(super) const fn bits(self) -> u8 {
        match self {
            Format::Bytes => 8,
            Format::Words => 16,
            Format::Longs => 32,
        }
    }

    pub(super) const fn size(self) -> usize {
        match self {
            Format::Bytes => 1,
            Format::Words => 2,
            Format::Longs => 4,
        }
    }

    /// `order` の順の値の並びを、下位が先の並びにする。同じ操作で元に戻る。
    pub(super) fn reorder(self, order: Order, bytes: &[u8]) -> Vec<u8> {
        let mut bytes = bytes.to_vec();
        if order == Order::Big {
            for unit in bytes.chunks_mut(self.size()) {
                unit.reverse();
            }
        }
        bytes
    }
}

#[derive(Clone, Debug)]
pub(super) struct Property {
    pub(super) kind: Atom,
    pub(super) format: Format,
    /// 値の並び (下位のバイトが先)。
    pub(super) data: Vec<u8>,
}
