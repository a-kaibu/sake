//! `SHFileOperation` の写すと移すの、元の並びと行き先の並びの組み合わせ方 (guest/shfileop2.golden)。

use super::{Flags, wild};

/// 元の並びと行き先の並びの組み合わせ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pairing {
    /// 元の一つに行き先の一つを、その名前そのものとして使う。
    Pairs,
    /// 前から組にして、組にならない残りは使わない。行き先がディレクトリかは組ごとに [`into_directory`] で決める。
    Zip,
    /// 一つ目の行き先を全ての元で使う。
    Single,
}

/// 二つの名前の並び。
#[derive(Clone, Copy, Debug)]
pub struct Lists<'a> {
    /// 元の名前。
    pub from: &'a [Vec<u16>],
    /// 行き先の名前。
    pub to: &'a [Vec<u16>],
}

impl Lists<'_> {
    /// 旗と並びから組み合わせ方を決める。
    ///
    /// # 契約
    /// - 後: FOF_MULTIDESTFILES が無ければ `Single`。元と行き先が同じ二つ以上の数でどちらにもワイルドカードが無ければ
    ///   `Pairs`。他は `Zip` (行き先が一つでも組にする)
    #[must_use]
    pub fn pairing(self, flags: Flags) -> Pairing {
        if !flags.many_destinations() {
            Pairing::Single
        } else if self.to.len() >= 2 && self.from.len() == self.to.len() && !self.from.iter().chain(self.to).any(|name| wild(name)) {
            Pairing::Pairs
        } else {
            Pairing::Zip
        }
    }
}

/// 一つの行き先へ写すか移すときの、元の並びと行き先の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Situation {
    /// 行き先がディレクトリとして在る。
    pub destination_is_directory: bool,
    /// 行き先の名前が区切りで終わる。
    pub trailing_separator: bool,
    /// 元が二つ以上ある。
    pub several_sources: bool,
    /// 元にワイルドカードがある。
    pub wildcard: bool,
}

/// 元をディレクトリの中へ置くか、行き先の名前そのものにするか。
///
/// # 契約
/// - 後: どれか一つでも当てはまれば中へ置く
#[must_use]
pub const fn into_directory(situation: Situation) -> bool {
    situation.destination_is_directory || situation.trailing_separator || situation.several_sources || situation.wildcard
}

/// 名前を、最後の `\` の前 (無ければ空) と後に分ける。
///
/// # 契約
/// - 後: 後の側に `\` は無い
#[must_use]
pub fn split_leaf(name: &[u16]) -> (&[u16], &[u16]) {
    let mut parts = name.rsplitn(2, |unit| *unit == super::BACKSLASH);
    match (parts.next(), parts.next()) {
        (Some(leaf), Some(parent)) => (parent, leaf),
        (Some(leaf), None) => (&[], leaf),
        (None, _) => (&[], name),
    }
}
