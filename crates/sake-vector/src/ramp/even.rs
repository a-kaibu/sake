//! 等間隔に取った色の表を、停止点から作る。

use crate::Refusal;
use crate::blend::Level;
use crate::color::{Route, converted};
use sake_num::{Absent, OrAbsent as _};
use crate::blend::{part, share};
use crate::form::count;
use crate::image::Pixel;
use crate::real::{Real, displayed};
use super::{Color, LAST_STEP, Mix, NEAR, Stop, between_stops, mixed, near};

/// 0 から 1 の整った色の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Even {
    /// 初めの位置が 0、最後の位置が 1 の、位置の順の色。
    stops: Vec<Stop>,
    /// 0 より前の色。
    pub(super) before: Color,
    /// 1 より後の色。
    pub(super) after: Color,
}

impl Even {
    /// ブラシの色の並び `stops` を、混ぜ方 `mix` の 0 から 1 の並びにする。
    ///
    /// # 契約
    /// - 拒む: NaN の位置か、並びが無ければ `GradientPosition`
    /// - 後: 光の強さで混ぜるなら色を明るさから直し、透けを掛けて混ぜるなら掛けてから、[`Even::new`] の並び @test(sake::guests d2dpaint::the_default_host_matches_windows) @test(sake::guests d2dradialfill::the_default_host_matches_windows)
    pub(super) fn prepared(stops: Vec<Stop>, mix: Mix) -> Result<Even, Refusal> {
        if stops.iter().any(|stop| !stop.at.at_most(stop.at)) {
            return Err(Refusal::GradientPosition);
        }
        let stops = match mix {
            Mix::Encoded(_) => stops,
            Mix::Linear => stops.into_iter().map(|Stop { at, color }| Stop { at, color: converted(Route::Decode, color.map(share)) }).collect(),
            Mix::Premultiplied(_) => stops.into_iter().map(|Stop { at, color }| Stop { at, color: premultiplied(color.map(share)) }).collect(),
        };
        Even::new(stops).ok_or(Refusal::GradientPosition)
    }

    /// 頼まれた並び `stops` を、0 から 1 の並びにする。
    ///
    /// # 契約
    /// - 拒む: 並びが無ければ `None`
    /// - 後: 位置の順に並べ、0 と 1 をまたぐ所は混ぜた色で切り、同じ位置の色は初めと最後の二つだけを残す。並びが無ければ `None` @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub(super) fn new(mut stops: Vec<Stop>) -> Option<Even> {
        stops.sort_by(|a, b| if a.at.below(b.at) { core::cmp::Ordering::Less } else if b.at.below(a.at) { core::cmp::Ordering::Greater } else { core::cmp::Ordering::Equal });
        let (zero, one) = (Real::ZERO, Real::ONE);
        let (first, last) = (*stops.first()?, *stops.last()?);
        let inside = stops.iter().position(|stop| near(stop.at, zero) || !stop.at.below(zero));
        let mut held: Vec<Stop> = Vec::new();
        let (before, rest) = match inside {
            None => (last.color, stops.len()),
            Some(at) => {
                let found = stops.get(at)?;
                if near(found.at, zero) {
                    let same = stops.iter().skip(at).take_while(|stop| near(stop.at, zero)).count();
                    let next = at.saturating_add(same);
                    held.push(Stop { at: zero, color: stops.get(next.saturating_sub(1))?.color });
                    (found.color, next)
                } else if let Some(previous) = at.checked_sub(1).and_then(|at| stops.get(at)) {
                    (between_stops(previous, found, zero), at)
                } else {
                    (first.color, 0)
                }
            }
        };
        if held.is_empty() {
            held.push(Stop { at: zero, color: before });
        }
        let mut run = 1_u32;
        let mut next = rest;
        while let Some(stop) = stops.get(next).filter(|stop| stop.at.below(one) && !near(stop.at, one)) {
            match held.last_mut().filter(|held| near(held.at, stop.at)) {
                Some(held) if run >= 2 => held.color = stop.color,
                Some(Stop { at, .. }) => {
                    let at = *at;
                    held.push(Stop { at, color: stop.color });
                    run = 2;
                }
                None => {
                    held.push(*stop);
                    run = 1;
                }
            }
            next = next.saturating_add(1);
        }
        let (end, after) = match stops.get(next) {
            None => (last.color, last.color),
            Some(stop) if near(stop.at, one) => {
                let mut last = stop.color;
                while let Some(same) = stops.get(next.saturating_add(1)).filter(|same| near(same.at, one)) {
                    last = same.color;
                    next = next.saturating_add(1);
                }
                (stop.color, last)
            }
            Some(stop) => {
                let color = next.checked_sub(1).and_then(|at| stops.get(at)).map(|previous| between_stops(previous, stop, one)).absent(Absent::PastEnd, first.color);
                (color, color)
            }
        };
        held.push(Stop { at: one, color: end });
        Some(Even { stops: held, before, after })
    }

    /// 前と後の色の真ん中の色。
    ///
    /// # 契約
    /// - 後: 半分ずつ混ぜた色 @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub(super) fn middle(&self) -> Color {
        mixed(self.before, self.after, Real::HALF)
    }

    /// `pieces` 個に等しく分けた一つずつの色。
    ///
    /// # 契約
    /// - 後: 色の変わる位置を挟まない所は真ん中の色、挟む所は重なる長さで重み付けした平均を、混ぜ方 `mix` で画素にした並び @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub(super) fn pieces(&self, pieces: u32, mix: Mix) -> Vec<Pixel> {
        let size = Real::ONE / count(pieces);
        let half = size * Real::HALF;
        let mut found = Vec::new();
        let mut rest = self.stops.as_slice();
        let mut piece = 0;
        while let [first, second, ..] = rest {
            let end = (second.at * count(pieces)).floored().clamp(0, pieces.cast_signed()).cast_unsigned();
            while piece < end {
                found.push(pixel(between_stops(first, second, count(piece) * size + half), mix));
                piece = piece.saturating_add(1);
            }
            if piece >= pieces {
                break;
            }
            let (low, high) = (count(piece) * size, count(piece.saturating_add(1)) * size);
            let (color, after) = weighed(rest, (low, high), count(pieces));
            found.push(pixel(color, mix));
            rest = after;
            piece = piece.saturating_add(1);
        }
        found
    }
}

/// 位置 `low` から `high` までの、色の変わる位置を挟む所の平均の色と、続きの並び。
///
/// # 契約
/// - 後: 重なる区間の真ん中の色を、長さに `pieces` を掛けた重みで足した色と、`high` を含む区間から後の並び @test(sake::guests d2dpaint::the_default_host_matches_windows)
fn weighed(stops: &[Stop], (low, high): (Real, Real), pieces: Real) -> (Color, &[Stop]) {
    let mut total = [Real::ZERO; 4];
    let mut rest = stops;
    while let (Some(first), Some(second)) = (rest.first(), rest.get(1)) {
        let more = rest.get(2..).absent(Absent::PastEnd, &[]);
        let start = low.larger(first.at);
        let length = high.smaller(second.at) - start;
        if Real::ZERO.at_most(length) && !length.abs().below(NEAR) {
            let color = between_stops(first, second, length * Real::HALF + start);
            let weight = length * pieces;
            let ([a, b, c, d], [e, f, g, h]) = (total, color);
            total = [a + e * weight, b + f * weight, c + g * weight, d + h * weight];
        }
        // 同じ位置の二色の間には長さが無い。
        let skip = more.first().is_some_and(|third| second.at.equals(third.at));
        if !second.at.below(high) || more.len() <= usize::from(skip) {
            break;
        }
        rest = rest.get(if skip { 2 } else { 1 }..).absent(Absent::PastEnd, &[]);
    }
    (total, rest)
}

/// 最も近い整数 (同じ近さなら大きい方) を、0 から `most` に収めた数。
///
/// # 契約
/// - 後: 収めた整数 @kani(d2d_half_up)
#[must_use]
pub fn half_up(value: Real, most: u16) -> u16 {
    let near = value.nearest();
    let up = (Real::from_int(near) - value).equals(-Real::HALF);
    let [low, high, ..] = near.saturating_add(i32::from(up)).clamp(0, i32::from(most)).to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 色 `color` を、混ぜ方 `gamma` の並びの画素にする。
///
/// # 契約
/// - 後: 0 から 1 に収め、sRGB で混ぜた色は透けを掛けてから、光の強さで混ぜた色は明るさのバイトに直してから透けを掛けた画素 @test(sake::guests d2dpaint::the_default_host_matches_windows)
pub(super) fn pixel(color: Color, mix: Mix) -> Pixel {
    let color = match mix {
        Mix::Encoded(Route::Decode) => converted(Route::Decode, color.map(share)),
        Mix::Premultiplied(Route::Decode) => premultiplied(converted(Route::Decode, straightened(color.map(share)))),
        Mix::Premultiplied(Route::Encode) => straightened(color.map(share)),
        Mix::Encoded(Route::Same | Route::Encode) | Mix::Premultiplied(Route::Same) | Mix::Linear => color,
    };
    let [red, green, blue, alpha] = color.map(share);
    let full = Real::of(255.0);
    let whole = |value: Real| {
        let [low, _] = half_up(value * full, 255).to_le_bytes();
        low
    };
    let level = whole(alpha);
    match mix {
        Mix::Encoded(Route::Same | Route::Decode) => return [whole(blue * alpha), whole(green * alpha), whole(red * alpha), level],
        Mix::Premultiplied(Route::Same | Route::Decode) => return [whole(blue), whole(green), whole(red), level],
        // sRGB へ直す色は、光の強さで混ぜた色と同じ表を通る。
        Mix::Encoded(Route::Encode) | Mix::Premultiplied(Route::Encode) | Mix::Linear => {}
    }
    let shown = |value: Real| part(displayed(half_up(value * LAST_STEP, 3354)), Level(level));
    [shown(blue), shown(green), shown(red), level]
}

/// 赤、緑、青に透けを掛けた色。
///
/// # 契約
/// - 後: 透けはそのまま @test(sake::guests d2dstops1::the_default_host_matches_windows)
fn premultiplied([red, green, blue, alpha]: Color) -> Color {
    [red * alpha, green * alpha, blue * alpha, alpha]
}

/// 透けを掛けた色から、掛ける前の色。透けが 0 なら黒。
///
/// # 契約
/// - 後: 透けはそのまま @test(sake::guests d2dstops1::the_default_host_matches_windows)
fn straightened([red, green, blue, alpha]: Color) -> Color {
    if alpha.is_zero() {
        return [Real::ZERO; 4];
    }
    [red / alpha, green / alpha, blue / alpha, alpha]
}
