//! 帯の画素ごとの、テクスチャの段の深さ。
//!
//! 深さは 2^11 を一段とする整数で、負なら拡大。帯を塗り始めから 16 画素ごとに分け、分けた所の両端の深さだけを平面の傾きから求めて、間は整数の歩みで混ぜる
//! (実機: guest/d3d7level.golden と guest/d3d7thin.golden)。

use super::Beyond;
use super::float::{single, truncate};

/// 一段の深さ。
const ONE: i64 = 1 << 11;
/// 段の選び方の要る画素の数の単位。
const CHUNK: i64 = 16;
/// 深さの下限の、使う一番大きい段の深さとの差。
const FLOOR: i64 = -15;
/// 拡大の深さ。段を選ばない図形 (線・点) の画素は、どれもこの深さになる。
pub(super) const ENLARGED: i64 = FLOOR;
/// 単精度の仮数の 1。ずらす量は、仮数の桁のまま足す (実機: guest/d3d7lean.golden の most)。
const UNIT: f32 = 8_388_608.0;
/// 二つの向きの傾きから長さを見積もるときの、短い方の重み。
const SHORT: f32 = 11.0 / 32.0;

/// テクスチャの大きさと、段の選び方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ladder {
    /// 一番大きい段の幅と高さ。
    pub size: [f32; 2],
    /// 段の数。
    pub levels: i64,
    /// 深さに足す段の数 (D3DTSS_MIPMAPLODBIAS)。
    pub bias: f32,
    /// 使う一番大きい段 (D3DTSS_MAXMIPLEVEL)。
    pub least: i64,
}

/// テクスチャの追い方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cover {
    /// 貼らない。
    Bare,
    /// 段も拡大と縮小の別も選ばずに貼る。
    Flat,
    /// 画素ごとに段の深さを求めて貼る。
    Laddered(Ladder),
}

/// 揃えた rhw を掛けた横・縦と、揃えた rhw。
pub(super) type Place = [f32; 3];

/// 帯の画素の段の深さを、塗る向きに一つずつ返す歩み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Depths {
    ladder: Ladder,
    /// 初めの画素の値と、塗る向きと下へ一画素ごとの変化。
    start: Place,
    across: Place,
    down: Place,
    length: i64,
    /// 狭い三角形か。帯の全部を初めの一画素の歩みで追う。
    narrow: bool,
    /// 今の 16 画素の、番号と、初めの深さと、一画素ごとの変化。
    chunk: Option<(i64, i64, i64)>,
}

/// 二つの向きの長さの見積もり。
fn reach(a: f32, b: f32) -> f32 {
    let (a, b) = (a.abs(), b.abs());
    a.max(b) + a.min(b) * SHORT
}

impl Depths {
    /// 帯の初めの画素の前。`start` と `change` は塗る向きの値、`down` は下への変化。
    pub(super) const fn new(ladder: Ladder, (start, across, down): (Place, Place, Place), (length, narrow): (i64, bool)) -> Self {
        Self { ladder, start, across, down, length, narrow, chunk: None }
    }

    /// 初めの画素から塗る向きに `x` 画素の所の、平面の傾きから求めた深さ。
    ///
    ///   ずらしてから、使う一番大きい段の 15 手前と、一番小さい段の終わりの間に収める
    fn exact(&self, x: i64) -> Result<i64, Beyond> {
        let x = single(x).ok_or(Beyond)?;
        let ([u, v, w], [du, dv, dw], [eu, ev, ew]) = (self.start, self.across, self.down);
        let (u, v, w) = (u + x * du, v + x * dv, w + x * dw);
        let [wide, high] = self.ladder.size;
        // 商の微分。rhw が負でも深さは決まる。掛ける順は guest/d3d7edge.golden の size で確かめた。
        let near = 1.0 / w;
        let slope = |value: f32, change: f32, drift: f32, size: f32| (change * near - value * near * near * drift) * size;
        let right = reach(slope(u, du, dw, wide), slope(v, dv, dw, high));
        let below = reach(slope(u, eu, ew, wide), slope(v, ev, ew, high));
        let bits = right.max(below).to_bits();
        let raw = i64::from(bits).wrapping_sub(i64::from(1.0f32.to_bits()));
        let shift = truncate(self.ladder.bias * UNIT).ok_or(Beyond)?;
        let low = self.ladder.least.wrapping_mul(ONE).wrapping_add(FLOOR);
        let high = self.ladder.levels.wrapping_mul(ONE).wrapping_sub(1);
        Ok((raw.wrapping_add(shift) >> 12).max(low).min(high))
    }

    /// 帯の、塗る向きに `at` 番目の画素の深さ。
    pub(super) fn at(&mut self, at: i64) -> Result<i64, Beyond> {
        let number = if self.narrow { 0 } else { at >> 4 };
        let first = number.wrapping_mul(CHUNK);
        let known = self.chunk;
        let (begin, step) = match known {
            Some((chunk, begin, step)) if chunk == number => (begin, step),
            Some(_) | None => {
                let count = if self.narrow { 1 } else { self.length.wrapping_sub(first).min(CHUNK) };
                let begin = self.exact(first)?;
                let end = self.exact(first.wrapping_add(count))?;
                (begin, end.wrapping_sub(begin).checked_div(count).ok_or(Beyond)?)
            }
        };
        self.chunk = Some((number, begin, step));
        Ok(begin.wrapping_add(at.wrapping_sub(first).wrapping_mul(step)))
    }
}
