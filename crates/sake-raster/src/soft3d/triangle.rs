//! 三角形の辺の歩みと、行ごとの色の帯。

mod walk;

pub use self::walk::{Walk};

use super::Beyond;
use crate::division::low32;
use super::float::{FRACTION, ceiling, divide, floor, multiply, single, truncate};
use super::planes::{Below, Span, Values};

/// 横に切らない三角形の帯の長さの上限。これより広い三角形は行ごとに左右の端で切り、この長さごとに色を取り直す。
const CHUNK: i64 = 0x100;
/// 一画素の色の変化 (8.8) がこれ以上なら、一画素ずつ色を取り直す。
const STEEP: f32 = 32768.0;

/// 三角形の頂点。
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    /// 画面の列。
    pub x: f32,
    /// 画面の行。
    pub y: f32,
    /// 混ぜる値。
    pub values: Values,
}

/// 段の深さを、帯の長さによらず一画素の歩みで追う三角形の、頂点の列の幅の上限。
const NARROW: i64 = 16;

/// 歩みを止める矩形 (画素)。右と下は含まない。
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    /// 左の端。
    pub left: i64,
    /// 上の端。
    pub top: i64,
    /// 右の端。
    pub right: i64,
    /// 下の端。
    pub bottom: i64,
}

/// 辺の歩み。今の行の列と、31 ビットの小数部。
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub(super) column: i64,
    pub(super) error: u32,
    /// 小数部が溢れない行で進む列。
    pub(super) whole: i64,
    /// 一行ごとに小数部へ足す量 (2 の補数)。
    pub(super) fraction: u32,
    /// 小数部が溢れた行で進む列。
    pub(super) carried: i64,
}

impl Edge {
    /// 最初の行で列 `x` を通り、一行ごとに `slope` だけ動く辺。
    fn new(x: f32, slope: f32, advances: bool) -> Result<Self, Beyond> {
        let column = ceiling(x).ok_or(Beyond)?;
        let below = floor(x).and_then(single).ok_or(Beyond)?;
        let error = low_31(truncate(multiply(x - below, FRACTION)).ok_or(Beyond)?.wrapping_sub(1));
        let whole = truncate(slope).ok_or(Beyond)?;
        let Some(below) = single(whole) else {
            return if advances { Err(Beyond) } else { Ok(Self { column, error, whole: 0, fraction: 0, carried: 0 }) };
        };
        let fraction = low32(truncate(multiply(slope - below, FRACTION)).ok_or(Beyond)?);
        let carried = if slope < 0.0 { whole.checked_sub(1) } else { whole.checked_add(1) }.ok_or(Beyond)?;
        Ok(Self { column, error, whole, fraction, carried })
    }

    /// 次の行へ進む。
    ///
    /// # 契約
    /// - 後: 列と小数部を合わせた固定小数点の値に傾きを足した。小数部が溢れたら真 @kani(d3d7_an_edge_steps_by_its_slope)
    pub(super) const fn step(&mut self) -> bool {
        let sum = self.error.wrapping_add(self.fraction);
        self.error = sum & 0x7fff_ffff;
        let carried = sum != self.error;
        self.column = self.column.wrapping_add(if carried { self.carried } else { self.whole });
        carried
    }
}

/// 辺があれば、次の行へ進める。
const fn stepped(edge: &mut Option<Edge>) {
    if let Some(edge) = edge {
        edge.step();
    }
}

/// 下 31 ビット。
const fn low_31(value: i64) -> u32 {
    low32(value) & 0x7fff_ffff
}

/// 頂点を行の順に並べる。
fn sorted([a, b, c]: [Corner; 3]) -> [Corner; 3] {
    if b.y >= a.y {
        if c.y >= b.y {
            [a, b, c]
        } else if c.y >= a.y {
            [a, c, b]
        } else {
            [c, a, b]
        }
    } else if c.y > b.y {
        if c.y < a.y { [b, c, a] } else { [b, a, c] }
    } else {
        [c, b, a]
    }
}
