//! 命令を、シェーダーの区画の語の並びにする。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::numbers::{short, small};
use crate::lower::allocate::Seats;
use crate::lower::code::{Base, Cell, Copies, Fetch, Inst, Op, Out, Step, Target};
mod operands;
mod fetching;

/// 物の、割り当てた番号と次元と答えの型。
#[derive(Clone, Copy, Debug)]
pub(super) struct Bound {
    /// 割り当てた番号。
    pub(super) slot: u32,
    /// 次元の番号。
    pub(super) dimension: u32,
    /// 成分ごとの答えの型 (4 ビットずつ)。
    pub(super) returns: u32,
}

/// 語を並べている途中。
pub(super) struct Writer<'a> {
    /// 語。
    pub(super) words: Vec<u32>,
    /// 割り当て。
    pub(super) seats: &'a Seats,
    /// 写しの入れ替えに使うレジスタ。
    pub(super) spare: u32,
    /// `spare` を使った。
    pub(super) spared: bool,
    /// `cbuffer` の番号ごとの、割り当てた番号。
    pub(super) blocks: BTreeMap<usize, u32>,
    /// 物の変数と並びの中の番号から、割り当て。
    pub(super) things: BTreeMap<(usize, u32), Bound>,
    /// 5 以上か。
    pub(super) modern: bool,
    /// 並びに書いた命令の数。
    pub(super) count: u32,
    /// あるはずの成分か割り当てが無かった (翻訳を拒む)。
    pub(super) lost: bool,
}

/// 引数の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// 1つの成分。
    Single,
    /// 4 個の成分。
    Four,
}

/// 引数の種類の番号。
mod kind {
    pub(super) const TEMP: u32 = 0;
    pub(super) const INPUT: u32 = 1;
    pub(super) const OUTPUT: u32 = 2;
    pub(super) const ARRAY: u32 = 3;
    pub(super) const SAMPLER: u32 = 6;
    pub(super) const RESOURCE: u32 = 7;
    pub(super) const CONSTANT: u32 = 8;
    pub(super) const TABLE: u32 = 9;
    pub(super) const NULL: u32 = 13;
    pub(super) const RASTERIZER: u32 = 14;
}

/// 4 個の成分の読み方の語の部分。
///
/// # 契約
/// - 後: 4 個の成分の読み方の語の部分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn([u8; 4]) -> u32)]
fn swizzle(lanes: [u8; 4]) -> u32 {
    lanes.iter().rev().fold(0, |sum, &lane| (sum << 2) | u32::from(lane & 3))
}

/// `at` から書かれた成分だけの、`lanes` の順の成分の並び。空きは最初の成分で埋める。
///
/// # 契約
/// - 後: `at` から書かれた成分だけの、`lanes` の順の成分の並び。空きは最初の成分で埋める @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[(u8, u8)]) -> [u8; 4])]
fn spread(lanes: &[(u8, u8)]) -> [u8; 4] {
    let first = lanes.iter().min_by_key(|own| own.0).map(|own| own.1).absent(Absent::Empty, 0);
    [0, 1, 2, 3].map(|to| lanes.iter().find(|own| own.0 == to).map(|own| own.1).absent(Absent::NotFound, first))
}

/// 二つの書き先の (書き先の成分, 引数の番号) を合わせたもの。
///
/// # 契約
/// - 拒む: 同じ書き先の成分が違う番号の引数を読むなら `None`
/// - 後: どちらの組も含み、書き先の成分は一つずつ @test(shared_lanes_hold_both_targets)
#[flux_rs::spec(fn(&[(u8, u8)], &[(u8, u8)]) -> Option<Vec<(u8, u8)>>)]
fn shared(first: &[(u8, u8)], second: &[(u8, u8)]) -> Option<Vec<(u8, u8)>> {
    let mut all = first.to_vec();
    for &(to, from) in second {
        match all.iter().find(|own| own.0 == to) {
            Some(&(_, other)) if other != from => return None,
            Some(_) => {}
            None => all.push((to, from)),
        }
    }
    Some(all)
}

/// 番号の語。
type Index = (u32, Option<(u32, u8)>);

impl Writer<'_> {
    /// 番号 1 つか 2 つの引数の頭の語に付ける、番号の形。
    ///
    /// # 契約
    /// - 後: 番号 1 つか 2 つの引数の頭の語に付ける、番号の形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&[Index]) -> u32)]
    fn ranked(all: &[Index]) -> u32 {
        let rank = short(all.len());
        all.iter().enumerate().fold(rank << 20, |sum, (at, (number, moved))| {
            let form = match (moved, number) {
                (None, _) => 0,
                (Some(_), 0) => 2,
                (Some(_), _) => 3,
            };
            sum | (form << (short(at).saturating_mul(3).saturating_add(22)))
        })
    }

    /// 引数の語。
    ///
    /// # 契約
    /// - 後: 引数の語 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32, &[Index]) -> ())]
    fn operand(&mut self, head: u32, modifier: u32, all: &[Index]) {
        let own = head | Self::ranked(all);
        if modifier == 0 {
            self.words.push(own);
        } else {
            self.words.push(own | 0x8000_0000);
            self.words.push(1 | (modifier << 6));
        }
        for &(number, moved) in all {
            match moved {
                None => self.words.push(number),
                Some((register, lane)) => {
                    if number != 0 {
                        self.words.push(number);
                    }
                    self.words.push(0x0010_000a | (u32::from(lane) << 4));
                    self.words.push(register);
                }
            }
        }
    }

    /// 値の成分の割り当て。
    ///
    /// # 契約
    /// - 後: 値の成分の割り当て。無ければ失ったと印を付ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, (usize, u8)) -> (u32, u8))]
    fn seat(&mut self, lane: (usize, u8)) -> (u32, u8) {
        let found = self.seats.get(&lane).copied();
        self.kept(found, (0, 0))
    }

    /// 番号の成分の割り当て。
    ///
    /// # 契約
    /// - 後: 番号があれば、その割り当て @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Option<(usize, u8)>) -> Option<(u32, u8)>)]
    fn moved(&mut self, index: Option<(usize, u8)>) -> Option<(u32, u8)> {
        index.map(|lane| self.seat(lane))
    }

    /// あるはずの物 `found`。無ければ失ったと印を付け (翻訳を拒む)、語の形だけを保つ `shape` を返す。
    ///
    /// # 契約
    /// - 後: `found` の中身。無ければ `shape` で、`lost` が真 @test(sake-hlsl lower::emit::tests::a_missing_value_marks_the_writer)
    #[flux_rs::spec(fn(&mut Self, Option<T>, T) -> T)]
    fn kept<T>(&mut self, found: Option<T>, shape: T) -> T {
        self.lost |= found.is_none();
        found.absent(Absent::NotFound, shape)
    }

    /// 成分 `cell` の、レジスタの中の成分。
    ///
    /// # 契約
    /// - 後: 成分 `cell` の、レジスタの中の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Cell) -> u8)]
    fn lane(&mut self, cell: Cell) -> u8 {
        match cell.base {
            Base::Lane(value, lane) => self.seat((value, lane)).1,
            Base::Input(_, lane) | Base::Constant(_, _, lane, _) | Base::Table(_, lane, _) => lane,
            Base::Word(_) | Base::Special(_) | Base::Thing(..) | Base::Unset(_) => 0,
            Base::Lost => self.kept(None, 0),
        }
    }

    /// 書かれた値の並びの中の成分 `cell` の語。決まっていない成分は 0。
    ///
    /// # 契約
    /// - 後: 書かれた値。決まっていなければ 0、他なら失ったと印を付ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Cell) -> u32)]
    fn literal(&mut self, cell: Cell) -> u32 {
        match cell.base {
            Base::Word(value) => value,
            Base::Unset(_) => 0,
            Base::Lane(..) | Base::Input(..) | Base::Constant(..) | Base::Table(..) | Base::Special(_) | Base::Thing(..) | Base::Lost => self.kept(None, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{BTreeMap, Seats, Writer, shared, spread};

    /// `sincos(float2, s, c)` を一つの出力の .xz と .yw へ書くと、引数は .xxyy で読む。
    #[test]
    fn interleaved_targets_read_their_own_sources() {
        let lanes = shared(&[(0, 0), (2, 1)], &[(1, 0), (3, 1)]).unwrap();
        assert_eq!(spread(&lanes), [0, 0, 1, 1]);
        assert_eq!(shared(&[(0, 0)], &[(0, 1)]), None);
    }

    proptest! {
        #[test]
        fn shared_lanes_hold_both_targets(first in prop::collection::btree_map(0u8..4, 0u8..4, 0..4), second in prop::collection::btree_map(0u8..4, 0u8..4, 0..4)) {
            let [a, b] = [&first, &second].map(|own| own.iter().map(|(&to, &from)| (to, from)).collect::<Vec<_>>());
            let agree = first.iter().all(|(to, from)| second.get(to).is_none_or(|other| other == from));
            match shared(&a, &b) {
                Some(all) => {
                    prop_assert!(agree);
                    let held = a.iter().chain(&b).all(|own| all.contains(own));
                    prop_assert!(held);
                }
                None => prop_assert!(!agree),
            }
        }
    }

    #[test]
    fn a_missing_value_marks_the_writer() {
        let seats = Seats::default();
        let mut writer = Writer { words: Vec::new(), seats: &seats, spare: 0, spared: false, blocks: BTreeMap::new(), things: BTreeMap::new(), modern: true, count: 0, lost: false };
        assert_eq!((writer.kept(Some(7), 0), writer.lost), (7, false));
        assert_eq!((writer.seat((3, 0)), writer.lost), ((0, 0), true));
    }
}
