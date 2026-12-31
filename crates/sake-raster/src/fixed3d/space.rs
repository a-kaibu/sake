//! 変換する頂点の空間: 行列とその混ぜ、光、頂点の霧。
//!
//! 節: D3D9.DRAW.XYZ、D3D8.BLEND.WEIGHTS (位置も法線も、行列ごとに変換した値に重みを掛けて足す)、D3D8.FOG.VERTEX (頂点の霧は、頂点で求めた割合を補間する)。

use sake_num::{Absent, OrAbsent as _};

use super::clip::{DEPTHS, Side};
use super::color::{byte, share};
use super::light::Lighting;
use super::pixel::FogMode;
use super::length::unit;
use super::texgen::{Matrix, product, solved, through, turned, undone};

/// 変換する頂点の空間。
#[derive(Clone, Debug, PartialEq)]
pub struct Space {
    /// D3DTS_WORLDMATRIX(0) から、混ぜる行列。番号で選ぶ混ぜ方では 256 個の全て。
    pub worlds: Vec<Matrix>,
    /// D3DRS_INDEXEDVERTEXBLENDENABLE で混ぜる重みの数。番号は使う重みのすぐ後ろの語の 4 バイトで、番号の順に混ぜるなら `None`。
    pub indexed: Option<usize>,
    /// D3DTS_VIEW。
    pub view: Matrix,
    /// D3DTS_PROJECTION。
    pub projection: Matrix,
    /// D3DRS_LOCALVIEWER。
    pub local: bool,
    /// D3DRS_NORMALIZENORMALS。
    pub unit: bool,
    /// 光。D3DRS_LIGHTING でなければ `None`。
    pub light: Option<Lighting>,
    /// 頂点の霧。
    pub haze: Option<Haze>,
    /// 切り取りの面の、WORLD を掛けた空間の係数。
    pub planes: Vec<[f32; 4]>,
}

/// 頂点で割合を求める霧 (D3DRS_FOGVERTEXMODE)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haze {
    /// 割合の決め方。
    pub mode: FogMode,
    /// 奥行でなく、カメラからの隔たりで決めるか (D3DRS_RANGEFOGENABLE)。
    pub range: bool,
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
    pub(super) fn bounds(&self) -> Vec<Side> {
        let whole = product(&self.view, &self.projection);
        DEPTHS.into_iter().chain(self.planes.iter().map(|plane| Side::Plane(solved(&whole, *plane)))).collect()
    }

    /// 行列の積。
    ///
    /// # 契約
    /// - 後: WORLD ごとに、左から先に作った積 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn frames(&self) -> Frames {
        let whole = self.worlds.iter().map(|world| {
            let seen = product(world, &self.view);
            Frame { seen, back: undone(&seen), clip: product(&seen, &self.projection) }
        });
        Frames { whole: whole.collect() }
    }

    /// 行列の番号 `k` の置いた値を `spot` が返す、重みの語 `weights` の和。
    ///
    /// # 契約
    /// - 後: 最後の値の重みは 1 から他の重みを引いた値 @test(sake::guests d3d8process::the_default_host_matches_windows) @test(sake::guests d3d8blend::the_default_host_matches_windows)
    pub(super) fn blended<F: Fn(usize) -> Option<[f32; 4]>>(&self, weights: &[u32], spot: F) -> [f32; 4] {
        let mut made = [0.0; 4];
        for (number, weight) in self.shares(weights) {
            made.iter_mut().zip(spot(number).absent(Absent::PastEnd, [0.0; 4])).for_each(|(sum, value)| *sum += weight * value);
        }
        made
    }

    /// 頂点の持たねばならない重みの語の数。
    ///
    /// # 契約
    /// - 後: 番号で選ぶ混ぜ方では、重みの数と番号の語の一つ @test(sake::guests d3d8blend::the_default_host_matches_windows)
    pub(super) fn needed(&self) -> usize {
        match self.indexed {
            Some(count) => count.saturating_add(1),
            None => self.worlds.len().saturating_sub(1),
        }
    }

    /// 混ぜる行列の番号と重み。
    ///
    /// # 契約
    /// - 後: 頂点の重みの後に、1 から他の重みを引いた値 @test(sake::guests d3d8light::the_default_host_matches_windows)
    fn shares(&self, weights: &[u32]) -> impl Iterator<Item = (usize, f32)> {
        let count = match self.indexed {
            Some(count) => count,
            None => self.worlds.len().saturating_sub(1),
        };
        let numbers = self.indexed.and_then(|count| weights.get(count)).map(|word| word.to_le_bytes());
        let mut rest = 1.0;
        (0..=count.min(3)).map(move |index| {
            let weight = if index == count { rest } else { weights.get(index).copied().map(f32::from_bits).absent(Absent::PastEnd, 0.0) };
            rest -= weight;
            let number = match numbers {
                Some(numbers) => numbers.get(index).copied().map(usize::from).absent(Absent::PastEnd, 0),
                None => index,
            };
            (number, weight)
        })
    }

    /// 位置 `place`、重みの語 `weights`、法線 `normal` の頂点を置いた所。
    ///
    /// # 契約
    /// - 後: 行列ごとに置いた値に重みを掛けた和。最後の行列の重みは 1 から他の重みを引いた値 @test(sake::guests d3d8light::the_default_host_matches_windows)
    pub(super) fn seat(&self, frames: &Frames, [x, y, z]: [f32; 3], weights: &[u32], normal: Option<[f32; 3]>) -> Seat {
        let mut made = Seat { camera: [0.0; 4], clip: [0.0; 4], normal: [0.0; 3] };
        for (frame, weight) in self.shares(weights).filter_map(|(number, weight)| Some((frames.whole.get(number)?, weight))) {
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
