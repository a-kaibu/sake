//! ID2D1DeviceContext の画像の範囲 (guest/d2dbounds.golden)。

use sake_vector::cover::{Edges, bounds};
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::canvases::Target;
use crate::cases::D2d1Case;
use crate::drawing::{put, refused};
use crate::effects::Effect;
use crate::lists::{Shape, State};
use crate::paints::{Painter, Painting, target};

/// 長さの単位の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Units {
    /// 描画先の横と縦の一インチの点の数。
    pub dots: [Real; 2],
    /// 長さの単位が画素か。
    pub pixels: bool,
}

/// 範囲を測る画像。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// 画素の大きさと、1/96 インチあたりの画素の数を持つビットマップ。
    Bitmap {
        /// 画素の幅と高さ。
        pixels: [u32; 2],
        /// 1/96 インチあたりの画素の数。
        scale: [Real; 2],
    },
    /// Flood の出力。
    Flood,
    /// 96 点のビットマップを切り抜く Crop の出力。
    Crop {
        /// 残す範囲の左、上、右、下 (1/4 画素)。
        area: [i32; 4],
        /// 入力の画素の幅と高さ。
        input: [u32; 2],
    },
    /// 長方形の塗りだけの記録。
    Rects(Vec<Edges>),
}

/// Flood の出力が広がる画素の数 (2^31)。
const ENDLESS: Real = Real::of(2_147_483_648.0);
/// 一単位が一画素の点の数。
const DPI: Real = Real::of(96.0);

/// 画像 `source` の、`units` の単位で測った範囲。測っていなければ `None`。
///
/// # 契約
/// - 後: ビットマップは原点からの大きさ、Flood は ±2^31 画素、記録は塗りを囲む長方形 @test(sake_d2d1_core::bounds::tests::local_bounds_follow_the_units) @test(sake::guests d2dbounds::the_default_host_matches_windows)
/// - 後: 単位が DIP で 96 点でない Crop と、画素の境でないか入力をはみ出す Crop と、空の記録は `None` @test(sake_d2d1_core::bounds::tests::local_bounds_follow_the_units)
#[must_use]
pub fn local(source: &Source, Units { dots, pixels }: Units) -> Option<Edges> {
    let per_unit = if pixels { [Real::ONE; 2] } else { dots.map(|dots| dots / DPI) };
    let [wide, high] = per_unit;
    match source {
        Source::Bitmap { pixels: [across, down], scale: [across_scale, down_scale] } => {
            let [across_scale, down_scale] = if pixels { [Real::ONE; 2] } else { [*across_scale, *down_scale] };
            Some([Real::ZERO, Real::ZERO, Real::from_int(across.cast_signed()) / across_scale, Real::from_int(down.cast_signed()) / down_scale])
        }
        Source::Flood => {
            let [x, y] = [ENDLESS / wide, ENDLESS / high];
            Some([-x, -y, x, y])
        }
        Source::Crop { area, input: [across, down] } => {
            let whole = area.iter().all(|edge| edge.rem_euclid(4) == 0);
            let [left, top, right, bottom] = area.map(|edge| edge.div_euclid(4));
            let inside = 0 <= left && left < right && right <= across.cast_signed() && 0 <= top && top < bottom && bottom <= down.cast_signed();
            let plain = pixels || dots.iter().all(|dots| dots.equals(DPI));
            (whole && inside && plain).then(|| [left, top, right, bottom].map(Real::from_int))
        }
        Source::Rects(rects) => {
            let (first, rest) = rects.split_first()?;
            let [left, top, right, bottom] = rest.iter().fold(*first, |[left, top, right, bottom], [l, t, r, b]| [left.smaller(*l), top.smaller(*t), right.larger(*r), bottom.larger(*b)]);
            let [across, down] = if pixels { dots.map(|dots| dots / DPI) } else { [Real::ONE; 2] };
            Some([left * across, top * down, right * across, bottom * down])
        }
    }
}

/// 画像のポインタ `image` の測り方。
fn source(painting: &mut dyn Painting, image: u32) -> Result<Source, D2d1Case> {
    if let Some(effect) = painting.output(image) {
        return match effect {
            Effect::Flood(_) => Ok(Source::Flood),
            Effect::Crop { area, input, .. } => {
                let (input, [across, down]) = painting.pictured(input)?;
                if across.equals(Real::ONE) && down.equals(Real::ONE) { Ok(Source::Crop { area, input: input.pixels() }) } else { Err(D2d1Case::UnmeasuredEffect) }
            }
            Effect::Noise(_)
            | Effect::ColorMatrix { .. }
            | Effect::Composite { .. }
            | Effect::Affine { .. }
            | Effect::Scale { .. }
            | Effect::Atlas { .. }
            | Effect::Arithmetic { .. }
            | Effect::Tone { .. }
            | Effect::Transfer { .. }
            | Effect::Spread { .. }
            | Effect::Neighbor { .. }
            | Effect::Blend { .. } => Err(D2d1Case::UnmeasuredEffect),
        };
    }
    if let Some(list) = painting.list(image) {
        if list.state != State::Closed {
            return Err(D2d1Case::UnmeasuredList);
        }
        return list
            .commands
            .iter()
            .map(|command| match (&command.shape, command.world == sake_vector::matrix::IDENTITY) {
                (Shape::Rect(rect), true) => Ok(*rect),
                (Shape::Rect(_) | Shape::Figure(_) | Shape::Whole, _) => Err(D2d1Case::UnmeasuredList),
            })
            .collect::<Result<_, _>>()
            .map(Source::Rects);
    }
    let (held, scale) = painting.pictured(image)?;
    Ok(Source::Bitmap { pixels: held.pixels(), scale })
}

/// 画像の、描画先 `this` の単位の範囲と、描画先。
fn measured(painting: &mut dyn Painting, this: u32, image: u32) -> Result<(Edges, [Real; 6]), Halt> {
    let source = source(painting, image).map_err(refused)?;
    let held: &mut Target = target(painting, this).map_err(refused)?;
    let units = Units { dots: held.dots, pixels: held.modes.pixels() };
    let matrix = held.state.matrix.map(Real::from_bits);
    let local = local(&source, units).ok_or_else(|| refused(D2d1Case::UnmeasuredImage))?;
    Ok((local, matrix))
}

/// ID2D1DeviceContext::GetImageLocalBounds。
///
/// # 契約
/// - 拒む: 描画先でないか、範囲を測っていない画像
/// - 後: 画像の範囲を書いて 0 @test(sake::guests d2dbounds::the_default_host_matches_windows)
pub fn get_image_local_bounds(mut painter: Painter<'_>, (this, image, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let (local, _) = measured(painter.painting, this.0, image.get())?;
    put(&mut painter.guest, out, &local.map(Real::bits))?;
    Ok(Answer::new(0))
}

/// ID2D1DeviceContext::GetImageWorldBounds。
///
/// # 契約
/// - 拒む: [`get_image_local_bounds`] と同じ
/// - 後: 画像の範囲を変換で移して囲む長方形を書いて 0 @test(sake::guests d2dbounds::the_default_host_matches_windows)
pub fn get_image_world_bounds(mut painter: Painter<'_>, (this, image, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let (local, matrix) = measured(painter.painting, this.0, image.get())?;
    put(&mut painter.guest, out, &bounds(matrix, local).map(Real::bits))?;
    Ok(Answer::new(0))
}

#[cfg(test)]
mod tests;
