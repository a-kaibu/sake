//! テクスチャの座標を、rhw の逆数を整数で追いながら画素ごとに戻す歩み。
//!
//! rhw は図形の中の最大が 0.95 になるように揃えて混ぜる。画素の逆数は、前の二つの画素から延ばした値を一度のニュートン法で直し、
//! rhw が小さい側の三つの画素では値が落ち着くまで直す (実機: guest/d3d7near.golden)。

use super::Beyond;
use super::float::truncate;

/// 揃えた rhw の最大の値。座標に掛ける値はこれ、逆数を取る値はその一つ下の単精度。
const TOP: f32 = 0.95;
const UNDER: f32 = f32::from_bits(TOP.to_bits() - 1);
/// 混ぜた rhw の小数部 2^31 と、混ぜた座標の小数部 2^20。
const WEIGHT: f32 = 2_147_483_648.0;
const PLACE: f32 = 1_048_576.0;
/// 逆数の小数部 2^16。
const PART: f32 = 65_536.0;
/// 直しを重ねる画素の数と、落ち着いたとみなす逆数の変化。
const SETTLED: i64 = 3;
const STILL: i64 = 32;
/// 直しを重ねる回数の上限。落ち着かなくても、ここまでの値を使う (実機: guest/d3d7jump.golden の rises 00 00 の行 2)。
const ROUNDS: u32 = 7;
/// 直しの倍率の 1。
const WHOLE: i64 = 1 << 15;
/// 倍率を 1 へ近づける回数の上限。64 ビットの倍率は 63 回で 1 に届く。
const HALVES: u32 = 63;

/// 図形の頂点の rhw を揃える倍率。三角形はいつも、線と点は 1 を越える rhw があるときだけ揃える (実機: guest/d3d7slope.golden の texture)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// 座標に掛ける倍率。
    pub place: f32,
    /// 逆数を取る倍率。
    pub weight: f32,
}

impl Scale {
    /// 遠近を付けないときの、揃えない倍率。
    pub const WHOLE: Self = Self { place: 1.0, weight: 1.0 };

    /// 線の両端か点の rhw のうち一番大きい値から。
    #[must_use]
    pub fn thin(most: f32) -> Self {
        if most > 1.0 { Self::new(most) } else { Self::WHOLE }
    }

    /// 三角形の頂点の rhw のうち一番大きい値から。
    #[must_use]
    pub fn new(most: f32) -> Self {
        Self { place: TOP / most, weight: UNDER / most }
    }
}

/// 逆数 `near` に掛ける直しの倍率。
const fn left_of(near: i64, weight: i64) -> Option<i64> {
    match near.checked_mul(weight) {
        Some(product) => Some((2 * WHOLE).wrapping_sub(product >> 32)),
        None => None,
    }
}

/// 逆数 `near` に倍率 `left` を掛ける。
const fn scaled(near: i64, left: i64) -> Option<i64> {
    match near.checked_mul(left) {
        Some(product) => Some((product >> 17).wrapping_mul(4)),
        None => None,
    }
}

/// 逆数 `near` を、rhw `weight` に対して一度直す。
pub(super) fn mended(near: i64, weight: i64) -> Option<i64> {
    scaled(near, left_of(near, weight)?)
}

/// 逆数 `near` を一度直し、正の値に留める。
pub(super) fn upheld(near: i64, weight: i64) -> Option<i64> {
    let mut left = left_of(near, weight)?;
    for _ in 0..=HALVES {
        let next = scaled(near, left)?;
        if next > 0 {
            return Some(next);
        }
        left = left.checked_add(WHOLE)? >> 1;
    }
    None
}

/// 逆数 `near` を、落ち着くまで直す。
fn settled(mut near: i64, weight: i64) -> Option<i64> {
    for _ in 0..ROUNDS {
        let next = upheld(near, weight)?;
        let moved = next.wrapping_sub(near).wrapping_abs();
        near = next;
        if moved <= STILL {
            break;
        }
    }
    Some(near)
}

/// 混ぜた rhw を固定小数点にする。
fn weighed(value: f32) -> Result<i64, Beyond> {
    let whole = truncate(value * WEIGHT).ok_or(Beyond)?;
    Ok(whole.wrapping_sub(whole >> 25))
}

/// 帯の画素のテクスチャの座標を、塗る向きに一つずつ返す歩み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Near {
    /// 今の画素の横・縦と rhw、一画素ごとの変化。
    place: [i64; 2],
    step: [i64; 2],
    weight: i64,
    drift: i64,
    /// 帯の始まりからの画素の数と、帯の長さ。
    at: i64,
    length: i64,
    /// 前の画素の逆数と、その前の画素の逆数。
    last: i64,
    before: i64,
}

impl Near {
    /// 帯の初めの画素の前。`start` と `change` は揃えた横・縦と rhw。
    pub(super) fn new([u, v, rhw]: [f32; 3], [across, down, drift]: [f32; 3], length: i64) -> Result<Self, Beyond> {
        let placed = |value: f32| truncate(value * PLACE).ok_or(Beyond);
        Ok(Self { place: [placed(u)?, placed(v)?], step: [placed(across)?, placed(down)?], weight: weighed(rhw)?, drift: weighed(drift)?, at: 0, length, last: truncate(PART * (1.0 / rhw)).ok_or(Beyond)?, before: 0 })
    }

    /// 今の画素の逆数。
    ///
    /// 初めの画素は単精度の割り算の値。rhw が小さい側の端の三つの画素では落ち着くまで直した値で、延ばした値が正でなければ前の画素の半分から直す (実機: guest/d3d7jump.golden)。ほかは一度直した値。
    fn nearness(&self) -> Result<i64, Beyond> {
        if self.at == 0 {
            return Ok(self.last);
        }
        let guess = if self.at == 1 { self.last } else { self.last.wrapping_mul(2).wrapping_sub(self.before) };
        let end = if self.drift < 0 { self.at >= self.length.wrapping_sub(SETTLED) } else { self.at <= SETTLED };
        if !end {
            return mended(guess, self.weight).ok_or(Beyond);
        }
        settled(if guess > 0 { guess } else { self.last >> 1 }, self.weight).ok_or(Beyond)
    }

    /// 次の画素の横と縦の座標 (2^36 を 1 とする)。
    pub(super) fn next(&mut self) -> Result<[i64; 2], Beyond> {
        let near = self.nearness()?;
        let ([u, v], [across, down]) = (self.place, self.step);
        let out = [u.checked_mul(near).ok_or(Beyond)?, v.checked_mul(near).ok_or(Beyond)?];
        self.place = [u.wrapping_add(across), v.wrapping_add(down)];
        self.weight = self.weight.wrapping_add(self.drift);
        self.at = self.at.wrapping_add(1);
        (self.before, self.last) = (self.last, near);
        Ok(out)
    }
}
