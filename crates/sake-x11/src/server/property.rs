//! ウィンドウの性質 (property)。

use crate::atom::Atom;
use crate::wire::Order;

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
