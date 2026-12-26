//! 頂点から画素へ混ぜる値の組と、その帯の中の歩み。
//!
//! どの値も色と同じ平面の歩みで混ざる。帯の中では、語にする値は始まりと変化をそれぞれ整数へ捨ててから足す。
//! テクスチャの座標は揃えた rhw を掛けて混ぜ、画素ごとに混ざった rhw の逆数を掛けて戻す ([`Near`])。

use super::Beyond;
use crate::division::low32;
use super::float::{low_word, truncate};
use super::level::{Cover, Depths, ENLARGED, Place};
use super::near::{Near, Scale};

/// 混ぜる値の数と、そのうち画素ごとに整数で足す値の数。
const COUNT: usize = 12;
const WORDS: usize = 9;

/// 頂点ごとか画素ごとの値。色と鏡面の色と霧は 8.8、深度は 2^32 を 1 とする値、テクスチャの座標は揃えた rhw を掛けた値。
///
/// 並びは、青・緑・赤・アルファ、鏡面の青・緑・赤、霧、深度、横、縦、揃えた rhw。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Values([f32; COUNT]);

/// 頂点の値。
#[derive(Clone, Copy, Debug)]
pub struct Given {
    /// 青・緑・赤・アルファ。
    pub color: [u8; 4],
    /// 鏡面の青・緑・赤。
    pub specular: [u8; 3],
    /// 霧の係数。65535 が元の色のまま。
    pub fog: f32,
    /// 深度 ([`super::float::deepened`] の値)。
    pub depth: f32,
    /// 奥行きの逆数。
    pub rhw: f32,
    /// 図形の頂点の rhw を揃える倍率。
    pub scale: Scale,
    /// テクスチャの座標。
    pub texture: [f32; 2],
}

impl Values {
    /// どの値も 0。
    pub const ZERO: Self = Self([0.0; COUNT]);

    /// 線の画素の値。始まりより手前へ延びた画素の、テクスチャのほかの値は 0 で止まる (実機: guest/d3d7range.golden の none line across)。
    pub(super) fn risen(self) -> Self {
        let up = |value: f32| value.max(0.0);
        let [blue, green, red, alpha, low, middle, high, fog, depth, u, v, rhw] = self.0;
        Self([up(blue), up(green), up(red), up(alpha), up(low), up(middle), up(high), up(fog), up(depth), u, v, rhw])
    }

    /// 頂点の値から。
    #[must_use]
    pub fn new(given: Given) -> Self {
        let word = |byte: u8| f32::from(byte) * 256.0;
        let ([blue, green, red, alpha], [low, middle, high], [u, v]) = (given.color.map(word), given.specular.map(word), given.texture);
        let near = given.rhw * given.scale.place;
        Self([blue, green, red, alpha, low, middle, high, given.fog, given.depth, u * near, v * near, given.rhw * given.scale.weight])
    }

    /// 値ごとの計算。
    pub(super) fn with<F: Fn(f32, f32) -> f32>(self, other: Self, mix: F) -> Self {
        let mut out = self;
        for (value, other) in out.0.iter_mut().zip(other.0) {
            *value = mix(*value, other);
        }
        out
    }

    /// `scale` 倍した `by` を足す (積と和をそれぞれ最近接に丸める)。
    pub(super) fn add_scaled(&mut self, scale: f32, by: Self) {
        for (total, part) in self.0.iter_mut().zip(by.0) {
            *total += scale * part;
        }
    }

    /// 語にする値の、一番大きい絶対値。
    pub(super) fn steepest(&self) -> f32 {
        let [blue, green, red, alpha, low, middle, high, fog, ..] = self.0;
        [blue, green, red, alpha, low, middle, high, fog].iter().fold(0.0f32, |most, value| most.max(value.abs()))
    }

    /// 色だけを見た組。ほかは 0。
    pub(super) const fn color(&self) -> [f32; 4] {
        let [blue, green, red, alpha, ..] = self.0;
        [blue, green, red, alpha]
    }

    /// 色のほかが同じか。
    pub(super) fn beyond_color(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).skip(4).all(|(mine, theirs)| mine == theirs)
    }

    /// 色を替えた組。
    pub(super) const fn with_color(self, [blue, green, red, alpha]: [f32; 4]) -> Self {
        let [_, _, _, _, low, middle, high, fog, depth, u, v, rhw] = self.0;
        Self([blue, green, red, alpha, low, middle, high, fog, depth, u, v, rhw])
    }

    /// テクスチャの座標と rhw。
    const fn place(&self) -> Place {
        let [_, _, _, _, _, _, _, _, _, u, v, rhw] = self.0;
        [u, v, rhw]
    }
}

/// 帯の中の霧。元の色に掛ける係数は画素ごとの語の上のバイト、霧の色は始まりの係数の上のバイトから、変化に霧の色を掛けた量で進む。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Haze {
    /// 帯の始まりの係数 (8.8) と、一画素ごとの変化。
    start: i64,
    change: i64,
    /// 始まりからの画素の数。
    at: i64,
}

impl Haze {
    /// 色のチャンネル `value` を、霧の色のチャンネル `fog` と混ぜる。
    ///
    /// 霧の色は、係数が増えるときだけ 4/256 ずつ遅く減り、増えはしない (実機: guest/d3d7slope.golden と guest/d3d7long.golden の fog)。
    #[must_use]
    pub(super) fn mixed(self, value: u8, fog: u8) -> u8 {
        let factor = self.start.wrapping_add(self.at.wrapping_mul(self.change)) >> 8;
        let begun = i64::from(fog).wrapping_mul(255i64.wrapping_sub(self.start >> 8));
        let down = i64::from(fog).wrapping_mul(self.change).wrapping_neg() >> 8;
        let step = if self.change > 0 { down.wrapping_add(4).min(0) } else { down };
        let sum = i64::from(value).wrapping_mul(factor).wrapping_add(begun).wrapping_add(self.at.wrapping_mul(step));
        let [byte, ..] = (sum >> 8).clamp(0, 255).to_le_bytes();
        byte
    }
}

/// 塗る画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dot {
    /// 列。
    pub x: i64,
    /// 行。
    pub y: i64,
    /// 青・緑・赤・アルファ (8.8 の固定小数点)。
    pub words: [u16; 4],
    /// 鏡面の青・緑・赤 (8.8)。
    pub specular: [u16; 3],
    /// 霧の係数。
    pub fog: Haze,
    /// 32 ビットの深度。
    pub depth: u32,
    /// テクスチャの座標 (2^36 を 1 とする)。貼らなければ 0。
    pub texture: [i64; 2],
    /// テクスチャの段の深さ (2^11 を一段とし、負なら拡大)。
    pub level: i64,
}

/// 三角形の帯の、下の行への変化。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Below {
    /// 一行下への変化。
    pub change: Values,
    /// 三角形の幅が、段の深さを一画素の歩みで追うほど狭いか。
    pub narrow: bool,
}

/// 横に並ぶ画素の帯。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// 最初の画素の列。描画先の右の端を越えることがあり、そのときは次の行のメモリへ続く。
    pub x: i64,
    /// 行。
    pub y: i64,
    /// 画素の数 (1 以上)。
    pub length: i64,
    /// 右から左へ塗るか。
    pub back: bool,
    /// 最初の画素の値と、一画素ごとの変化。
    pub start: Values,
    /// 塗る向きの一画素ごとの変化。
    pub change: Values,
    /// 三角形なら下の行への変化。段を選ばない図形 (線・点) なら `None`。
    pub down: Option<Below>,
}

/// 帯の画素を、塗る向きに一つずつ返す歩み。
#[derive(Clone, Copy, Debug)]
pub struct Dots {
    x: i64,
    y: i64,
    length: i64,
    back: bool,
    at: i64,
    /// 初めの画素の青・緑・赤・アルファ、鏡面の青・緑・赤、霧、深度と、一画素ごとの変化。
    start: [i64; WORDS],
    change: [i64; WORDS],
    /// テクスチャの座標。貼らなければ `None`。
    near: Option<Near>,
    /// 段の深さ。選ばなければ `None`。
    depths: Option<Depths>,
}

impl Dots {
    /// 帯の初めの画素の前。テクスチャの座標と段は `cover` の求めるものだけを追う。
    ///
    /// # Errors
    ///
    /// 値が 32 ビットの整数に入らなければ [`Beyond`]。
    pub fn new(span: Span, cover: Cover) -> Result<Self, Beyond> {
        let [blue, green, red, alpha, low, middle, high, fog, depth, u, v, rhw] = span.start.0;
        let start = [blue, green, red, alpha, low, middle, high, fog, depth];
        let [blue, green, red, alpha, low, middle, high, fog, depth, across, down, drift] = span.change.0;
        let change = [blue, green, red, alpha, low, middle, high, fog, depth];
        let near = if cover == Cover::Bare { None } else { Some(Near::new([u, v, rhw], [across, down, drift], span.length)?) };
        let depths = match (cover, span.down) {
            (Cover::Laddered(ladder), Some(down)) => Some(Depths::new(ladder, (span.start.place(), span.change.place(), down.change.place()), (span.length, down.narrow))),
            (Cover::Laddered(_), None) | (Cover::Bare | Cover::Flat, _) => None,
        };
        Ok(Self { x: span.x, y: span.y, length: span.length, back: span.back, at: 0, start: wholes(start)?, change: wholes(change)?, near, depths })
    }

    /// 次の画素。
    pub fn dot(&mut self) -> Result<Option<Dot>, Beyond> {
        let at = self.at;
        if at >= self.length {
            return Ok(None);
        }
        let x = if self.back { self.x.checked_sub(at) } else { self.x.checked_add(at) }.ok_or(Beyond)?;
        let ([blue, green, red, alpha, low, middle, high, fog, depth], [d_blue, d_green, d_red, d_alpha, d_low, d_middle, d_high, d_fog, d_depth]) = (self.start, self.change);
        let along = |start: i64, change: i64| start.wrapping_add(at.wrapping_mul(change));
        let word = |start: i64, change: i64| low_word(along(start, change));
        let words = [word(blue, d_blue), word(green, d_green), word(red, d_red), word(alpha, d_alpha)];
        let specular = [word(low, d_low), word(middle, d_middle), word(high, d_high)];
        let texture = textured(&mut self.near)?;
        let level = levelled(&mut self.depths, at)?;
        self.at = at.wrapping_add(1);
        Ok(Some(Dot { x, y: self.y, words, specular, fog: Haze { start: fog, change: d_fog, at }, depth: low32(along(depth, d_depth)), texture, level }))
    }
}

/// 帯の `at` 番目の画素の、テクスチャの段の深さ。
fn levelled(depths: &mut Option<Depths>, at: i64) -> Result<i64, Beyond> {
    match depths {
        Some(depths) => depths.at(at),
        None => Ok(ENLARGED),
    }
}

/// テクスチャの次の画素の座標。
fn textured(near: &mut Option<Near>) -> Result<[i64; 2], Beyond> {
    match near {
        Some(near) => near.next(),
        None => Ok([0; 2]),
    }
}

/// 値ごとの整数部。
fn wholes(values: [f32; WORDS]) -> Result<[i64; WORDS], Beyond> {
    let mut out = [0; WORDS];
    for (whole, value) in out.iter_mut().zip(values) {
        *whole = truncate(value).ok_or(Beyond)?;
    }
    Ok(out)
}
