//! 変換する頂点の空間: 行列とその混ぜ、光、頂点の霧。
//!
//! 節: D3D9.DRAW.XYZ、D3D8.BLEND.WEIGHTS (位置も法線も、行列ごとに変換した値に重みを掛けて足す)、D3D8.FOG.VERTEX (頂点の霧は、頂点で求めた割合を補間する)。

use super::clip::{DEPTHS, Side};
use super::color::{byte, share};
use super::light::Lighting;
use super::pixel::FogMode;
use super::length::unit;
use super::texgen::{Matrix, product, solved, through, turned, undone};

/// 変換する頂点の空間。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::win) struct Space {
    /// D3DTS_WORLDMATRIX(0) から、混ぜる行列。
    pub(in crate::win) worlds: Vec<Matrix>,
    /// D3DTS_VIEW。
    pub(in crate::win) view: Matrix,
    /// D3DTS_PROJECTION。
    pub(in crate::win) projection: Matrix,
    /// D3DRS_LOCALVIEWER。
    pub(in crate::win) local: bool,
    /// D3DRS_NORMALIZENORMALS。
    pub(in crate::win) unit: bool,
    /// 光。D3DRS_LIGHTING でなければ `None`。
    pub(in crate::win) light: Option<Lighting>,
    /// 頂点の霧。
    pub(in crate::win) haze: Option<Haze>,
    /// 切り取りの面の、WORLD を掛けた空間の係数。
    pub(in crate::win) planes: Vec<[f32; 4]>,
}

/// 頂点で割合を求める霧 (D3DRS_FOGVERTEXMODE)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Haze {
    /// 割合の決め方。
    pub(in crate::win) mode: FogMode,
    /// 奥行でなく、カメラからの隔たりで決めるか (D3DRS_RANGEFOGENABLE)。
    pub(in crate::win) range: bool,
}

/// 空間に置いた頂点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Seat {
    /// カメラの空間の位置。
    pub(super) camera: [f32; 4],
    /// 切り取りの空間の位置。
    pub(super) clip: [f32; 4],
    /// カメラの空間の法線。無い頂点なら 0。
    pub(super) normal: [f32; 3],
}

impl Haze {
    /// カメラの空間の奥行 `z`、カメラからの隔たり `far` の頂点の、霧の掛からない割合。
    ///
    /// # 契約
    /// - 後: 0 から 1 で止めて 8 ビットへ丸めた割合 @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, f32, f32) -> f32)]
    pub(super) fn clear(&self, z: f32, far: f32) -> f32 {
        share(byte(self.mode.clear(if self.range { far } else { z.abs() }, 0.0)))
    }
}

/// 一つの WORLD の変換。
#[derive(Clone, Debug)]
struct Frame {
    /// WORLD・VIEW の積。
    seen: Matrix,
    /// `seen` の逆行列。
    back: Matrix,
    /// WORLD・VIEW・PROJECTION の積。
    clip: Matrix,
}

/// 行列ごとの変換を先に済ませた空間。
#[derive(Clone, Debug)]
pub(super) struct Frames {
    /// WORLD ごとの変換。
    whole: Vec<Frame>,
}

impl Space {
    /// 左右と上下より先に切る面。
    ///
    /// # 契約
    /// - 後: 手前、奥、切り取りの面の順 @test(sake::guests d3d8light::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Vec<Side>)]
    pub(super) fn bounds(&self) -> Vec<Side> {
        let whole = product(&self.view, &self.projection);
        DEPTHS.into_iter().chain(self.planes.iter().map(|plane| Side::Plane(solved(&whole, *plane)))).collect()
    }

    /// 行列の積。
    ///
    /// # 契約
    /// - 後: WORLD ごとに、左から先に作った積 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Frames)]
    pub(super) fn frames(&self) -> Frames {
        let whole = self.worlds.iter().map(|world| {
            let seen = product(world, &self.view);
            Frame { seen, back: undone(&seen), clip: product(&seen, &self.projection) }
        });
        Frames { whole: whole.collect() }
    }

    /// 行列ごとに置いた値 `spots` に、重みの語 `weights` を掛けた和。
    ///
    /// # 契約
    /// - 後: 最後の値の重みは 1 から他の重みを引いた値 @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, &[u32], I) -> [f32; _])]
    pub(super) fn blended<I: Iterator<Item = [f32; 4]>>(&self, weights: &[u32], spots: I) -> [f32; 4] {
        let mut made = [0.0; 4];
        for (weight, spot) in self.shares(weights).zip(spots) {
            made.iter_mut().zip(spot).for_each(|(sum, value)| *sum += weight * value);
        }
        made
    }

    /// 行列ごとの重み。
    ///
    /// # 契約
    /// - 後: 頂点の重みの後に、1 から他の重みを引いた値 @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, &[u32]) -> _)]
    fn shares<'s>(&'s self, weights: &'s [u32]) -> impl Iterator<Item = f32> + 's {
        let last = self.worlds.len().saturating_sub(1);
        (0..self.worlds.len()).scan(1.0, move |rest, index| {
            let weight = if index == last { *rest } else { weights.get(index).copied().map_or(0.0, f32::from_bits) };
            *rest -= weight;
            Some(weight)
        })
    }

    /// 位置 `place`、重みの語 `weights`、法線 `normal` の頂点を置いた所。
    ///
    /// # 契約
    /// - 後: 行列ごとに置いた値に重みを掛けた和。最後の行列の重みは 1 から他の重みを引いた値 @test(sake::guests d3d8light::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, &Frames, [f32; _], &[u32], Option<[f32; _]>) -> Seat)]
    pub(super) fn seat(&self, frames: &Frames, [x, y, z]: [f32; 3], weights: &[u32], normal: Option<[f32; 3]>) -> Seat {
        let mut made = Seat { camera: [0.0; 4], clip: [0.0; 4], normal: [0.0; 3] };
        for (weight, frame) in self.shares(weights).zip(&frames.whole) {
            let add = |sums: &mut [f32], values: &[f32]| sums.iter_mut().zip(values).for_each(|(sum, value)| *sum += weight * value);
            add(&mut made.camera, &through([x, y, z, 1.0], &frame.seen));
            add(&mut made.clip, &through([x, y, z, 1.0], &frame.clip));
            if let Some(normal) = normal {
                add(&mut made.normal, &turned(normal, &frame.back));
            }
        }
        if self.unit && normal.is_some() {
            made.normal = unit(made.normal).0;
        }
        made
    }
}
