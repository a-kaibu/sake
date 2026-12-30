//! SIMD のレジスタとメモリの間の命令。

use super::{Address, Lane, Shape};
use crate::state::{Span, Vreg};

/// 構造体の読み書きの、レジスタとメモリの対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// レジスタの全ての要素。`members` 個のレジスタの同じ位置の要素がメモリで隣り合い、それを `groups` 回繰り返す。
    Whole {
        /// 一つのレジスタの形。
        shape: Shape,
        /// 繰り返しの数。
        groups: u32,
        /// 隣り合うレジスタの数。
        members: u32,
    },
    /// `members` 個のレジスタの、`index` 番目の要素だけ。
    One {
        /// 要素の幅。
        lane: Lane,
        /// 要素の番号。
        index: u32,
        /// レジスタの数。
        members: u32,
    },
    /// 一つの要素を、レジスタの全ての要素へ写す (読むだけ)。
    Replicate {
        /// 一つのレジスタの形。
        shape: Shape,
        /// レジスタの数。
        members: u32,
    },
}

impl Layout {
    /// 触れるバイト数。
    ///
    /// # 契約
    /// - 後: 触れる要素の数と幅の積 (64 以下) @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        let (lane, elements) = match self {
            Layout::Whole { shape, groups, members } => (shape.lane, shape.count.wrapping_mul(groups).wrapping_mul(members)),
            Layout::One { lane, members, .. } => (lane, members),
            Layout::Replicate { shape, members } => (shape.lane, members),
        };
        lane.bits().wrapping_shr(3).wrapping_mul(elements)
    }
}

/// SIMD のレジスタとメモリの間の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorMemory {
    /// 読む。上の余りは 0 になる。
    Load {
        /// 大きさ。
        size: Span,
        /// 書き込み先。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
    /// 書く。
    Store {
        /// 大きさ。
        size: Span,
        /// 値。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
    /// 続く二つを読む。
    LoadPair {
        /// 一つの大きさ。
        size: Span,
        /// 番地の小さい側の書き込み先。
        rt: Vreg,
        /// 番地の大きい側の書き込み先。
        rt2: Vreg,
        /// 番地。
        at: Address,
    },
    /// 続く二つを書く。
    StorePair {
        /// 一つの大きさ。
        size: Span,
        /// 番地の小さい側の値。
        rt: Vreg,
        /// 番地の大きい側の値。
        rt2: Vreg,
        /// 番地。
        at: Address,
    },
    /// 構造体を読む (LD1 から LD4、LD1R から LD4R)。
    LoadStructure {
        /// 対応。
        layout: Layout,
        /// 最初の書き込み先。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
    /// 構造体を書く (ST1 から ST4)。
    StoreStructure {
        /// 対応。
        layout: Layout,
        /// 最初の値。
        rt: Vreg,
        /// 番地。
        at: Address,
    },
}
