//! シェーダーを、隣り合う画素か頂点の [`LANES`] 個ずつ、同じ命令で進める。
//!
//! 画素の並びは横に [`ACROSS`] 個、縦に 2 個で、2×2 の組ごとに座標の差が求まる。

mod execute;
mod machine;

pub(super) use self::machine::Machine;
pub(super) use self::execute::Pause;
use self::machine::Frame;

mod lanes;

pub(super) use self::lanes::{operands, unsigned_high, signed_high, inner, moved_to, word, field_mask};
use self::lanes::{each, pair, truth, select, unary, binary};

use sake_num::{Absent, OrAbsent as _, host_len};

use super::compute::Bank;
use super::math;
use super::program::{Binary, Recipe, Lod, Moved, PARTS, Place, Read, Sample, Step, Unary, Value, Write, Source, Space, Atomic, Exit, TexelLoad, Form, SizeAsk};
use super::sizes::Extent;
mod access;
mod bits;

/// 一度に進める数。
pub(super) const LANES: usize = 16;
/// 画素の並びの、一行の数。
pub(super) const ACROSS: usize = 8;
/// 一つの繰り返しの回数の上限 (Windows は長く終わらないシェーダーの装置を失う)。
pub(super) const MOST_ROUNDS: usize = 1 << 20;

/// 一つの要素の、全ての並びの値。
pub(super) type Lane = [u32; LANES];
/// 一つのレジスタの、全ての並びの値。
pub(super) type Register = [Lane; PARTS];

/// 全てのビットが 1 の並び (真)。
pub(super) const ALL: Lane = [u32::MAX; LANES];
/// 0 の並び。
pub(super) const NONE: Lane = [0; LANES];

/// 標本を取る先。
pub(super) trait Sampling {
    /// 資源 `view` を取り方 `sampler` で、座標 `at` で標本する。
    ///
    /// # 契約
    /// - 後: 並べ替える前の、四つの要素
    fn sample(&self, view: usize, sampler: usize, at: &Register, level: Level<'_>, reference: Option<&Lane>, moved: [i32; 3]) -> Register;

    /// 資源 `view` のテクセルを、整数の番地 `at` (列・行・奥行きか枚・段) で読む。
    ///
    /// # 契約
    /// - 後: 並べ替える前の、四つの要素
    fn texel(&self, view: usize, at: &Register) -> Register;

    /// 資源 `view` の段 `level` の大きさと、枚と段の数。
    ///
    /// # 契約
    /// - 後: 結び付けていない口はすべて 0 で段は無い
    fn extent(&self, view: usize, level: u32) -> Extent;
}

/// 標本する段。
#[derive(Clone, Copy, Debug)]
pub(super) enum Level<'a> {
    /// 隣との座標の差から。
    Slopes,
    /// 渡した段。
    Given(&'a Lane),
    /// 隣との座標の差からの段に足す値。
    Biased(&'a Lane),
    /// 画素ごとの横と縦の傾き。
    Gradients(&'a Register, &'a Register),
}
