//! プログラムの画素の段を通して書く。画素は [`BATCH`] 個ずつ溜めて通し、渡された順に書く。

use sake_geom::Point;
use sake_glsl::Built;
use sake_num::{Absent, OrAbsent as _};
use core::num::TryFromIntError;

use sake_raster::shading::paint::{Linkage, Picture};

use super::{Fragment, Keeps, Pen, Rounding};
use crate::shape::loom::Sheeted;
use crate::texture::cloth::Coords;

mod quads;
pub(crate) use self::quads::Rows;

/// 窓の画素 `at` の中心。窓の画素は 16 ビットに収まる。
fn centre(at: u32) -> f32 {
    match u16::try_from(at) {
        Ok(at) => f32::from(at) + 0.5,
        Err(TryFromIntError { .. }) => f32::from(u16::MAX),
    }
}

/// 一度に画素の段に通す数 (シェーダーの機械の並びの数)。
const BATCH: usize = 16;

/// 図形の角の値を、重み `weights` で混ぜた値。重みは最後の角の他の角のもので、最後の角の重みは残り。
///
/// # 契約
/// - 後: 全ての角で同じ値は、その値のまま。重みが一つの角の 1 なら、その角の値 @test(values_mix_by_the_weights)
pub(crate) fn mixed<'v>(corners: impl Iterator<Item = &'v [f32]> + Clone, weights: [f32; 2]) -> Vec<f32> {
    let count = corners.clone().count();
    let Some(last) = corners.clone().last() else { return Vec::new() };
    let mut made = last.to_vec();
    for (corner, weight) in corners.take(count.saturating_sub(1)).zip(weights) {
        for ((made, value), base) in made.iter_mut().zip(corner).zip(last) {
            *made += weight * (value - base);
        }
    }
    made
}

/// プログラムで描く間の、画素の段と待っている画素。
#[derive(Debug)]
pub(crate) struct Programmed<'a> {
    /// 実行する命令。
    built: &'a Built,
    /// 定数のバッファ。
    constants: Vec<Vec<[u32; 4]>>,
    /// 画素の段の標本するテクスチャ。
    pictures: Vec<Picture>,
    /// 頂点ごとの、画素の段の読む値。
    varyings: Vec<Vec<f32>>,
    /// 今の図形の角の頂点の番号。
    corners: Vec<usize>,
    /// 平らな色にする値の位置と、今の図形の色を決める頂点。
    level: Vec<usize>,
    provoking: usize,
    /// `gl_FragCoord` と `gl_FrontFacing` を入れる値の位置と要素。
    located: Vec<(usize, usize)>,
    sided: Vec<(usize, usize)>,
    /// 画面の差を読むなら `gl_Turned` を入れる値の位置と要素。空なら画素ごとに通し、他は 2×2 の組で通す。
    turned: Vec<(usize, usize)>,
    /// 組の行の切り方。
    rows: Rows,
    /// 組で通すときの、待っている画素が組の何番目か。
    own: Vec<usize>,
    /// 今の図形が表か。
    front: bool,
    /// 今の図形の、角の重みを切り取りの座標の割る数で割った値と、割る数の逆数の平面。
    plane: Sheeted,
    /// 待っている画素。
    waiting: Vec<(Fragment, Keeps)>,
    /// 待っている画素の、画素の段の読む値。
    values: Vec<Vec<f32>>,
}

impl<'a> Programmed<'a> {
    /// 命令 `built` を定数 `constants` で通すもの。`varyings` は頂点の段の答え。
    ///
    /// # 契約
    /// - 後: 図形も画素も持たない @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn new(built: &'a Built, constants: Vec<Vec<[u32; 4]>>, pictures: Vec<Picture>, varyings: Vec<Vec<f32>>) -> Programmed<'a> {
        Programmed { built, constants, pictures, varyings, corners: Vec::new(), level: Vec::new(), provoking: 0, located: Vec::new(), sided: Vec::new(), turned: Vec::new(), rows: Rows::Ascending, own: Vec::new(), front: true, plane: Sheeted::default(), waiting: Vec::new(), values: Vec::new() }
    }
}

impl<'a> Programmed<'a> {
    /// 値の位置 `level` を、図形ごとに一つの頂点の値にするもの。
    ///
    /// # 契約
    /// - 後: その位置の値は図形の中で変わらない @test(sake::guests gl2fixed::the_default_host_matches_windows)
    pub(crate) fn flattened(self, level: Vec<usize>) -> Programmed<'a> {
        Programmed { level, ..self }
    }

    /// 値の位置 `located` に窓の座標を、`sided` に表裏を画素ごとに入れるもの。
    ///
    /// # 契約
    /// - 後: 画素の段はその位置に画素の値を読む @test(sake::guests gl2coord::the_default_host_matches_windows)
    pub(crate) fn windowed(self, located: Vec<(usize, usize)>, sided: Vec<(usize, usize)>) -> Programmed<'a> {
        Programmed { located, sided, ..self }
    }

    /// 画面の差を読むプログラムを、行の切り方 `rows` の 2×2 の組で通すもの。`turned` は `gl_Turned` を入れる値の位置。
    ///
    /// # 契約
    /// - 後: `turned` が空なら画素ごとに通す @test(sake::guests gl2deriv::the_default_host_matches_windows)
    pub(crate) fn sloped(self, turned: Vec<(usize, usize)>, rows: Rows) -> Programmed<'a> {
        Programmed { turned, rows, ..self }
    }
}

impl Programmed<'_> {
    /// 画素を列に入れて、列が一度に通す数になったかを返す。
    fn wait(&mut self, fragment: &Fragment, keeps: Keeps) -> bool {
        let coords = self.plane.at(Point { x: fragment.x, y: fragment.y });
        if self.turned.is_empty() {
            let values = self.values_at(&coords, fragment, [0.0; 2]);
            self.values.push(values);
        } else {
            let (offsets, own) = self.rows.quad(fragment.x, fragment.y);
            for offset in offsets {
                let values = self.values_at(&coords, fragment, offset);
                self.values.push(values);
            }
            self.own.push(own);
        }
        self.waiting.push((*fragment, keeps));
        self.waiting.len() >= BATCH
    }

    /// 画素 `fragment` から右へ `right`、上へ `above` 画素の所の、画素の段の読む値。`coords` はその画素の重みの平面。
    fn values_at(&self, coords: &Coords, fragment: &Fragment, [right, above]: [f32; 2]) -> Vec<f32> {
        let [first, second, inverse] = core::array::from_fn(|at| {
            let part = |parts: &[f32; 3]| parts.get(at).copied().absent(Absent::PastEnd, 0.0);
            part(&coords.at) + part(&coords.across) * right + part(&coords.up) * above
        });
        let weights = [first / inverse, second / inverse];
        let varyings = &self.varyings;
        let corners = self.corners.iter().map(|&corner| varyings.get(corner).map(Vec::as_slice).absent(Absent::PastEnd, &[]));
        let mut values = mixed(corners, weights);
        for &at in &self.level {
            let held = self.varyings.get(self.provoking).and_then(|vertex| vertex.get(at));
            if let (Some(value), Some(&held)) = (values.get_mut(at), held) {
                *value = held;
            }
        }
        // `gl_FragCoord.xy` は画素の中心。
        let window = [centre(fragment.x) + right, centre(fragment.y) + above];
        for &(at, part) in &self.located {
            if let (Some(value), Some(&made)) = (values.get_mut(at), window.get(part)) {
                *value = made;
            }
        }
        for &(at, _) in &self.sided {
            if let Some(value) = values.get_mut(at) {
                *value = if self.front { 1.0 } else { 0.0 };
            }
        }
        for &(at, _) in &self.turned {
            if let Some(value) = values.get_mut(at) {
                *value = self.rows.turned();
            }
        }
        values
    }

    /// 待っている画素を画素の段に通して、画素と色の組にする。
    fn shade_waiting(&mut self) -> Vec<((Fragment, Keeps), Option<[f32; 4]>)> {
        let waiting = core::mem::take(&mut self.waiting);
        let values = core::mem::take(&mut self.values);
        let linkage = Linkage { vertex: &self.built.vertex, pixel: &self.built.pixel, constants: &self.constants, pictures: &self.pictures };
        if self.turned.is_empty() {
            return waiting.into_iter().zip(linkage.pixels(&values)).collect();
        }
        let grouped: Vec<[Vec<f32>; 4]> = values.as_chunks::<4>().0.to_vec();
        let own = core::mem::take(&mut self.own);
        let colors = linkage.quads(&grouped).into_iter().zip(own).map(|(quad, own)| quad.get(own).copied().absent(Absent::PastEnd, None));
        waiting.into_iter().zip(colors).collect()
    }
}

impl<'a> Pen<'a> {
    /// この後の画素を、プログラムの画素の段に通して書く。
    ///
    /// # 契約
    /// - 後: [`Pen::is_programmed`] は真 @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn program(&mut self, program: Programmed<'a>) {
        self.program = Some(program);
    }

    /// プログラムで書くか。
    ///
    /// # 契約
    /// - 後: [`Pen::program`] の後なら真 @test(sake::guests gl2draw::the_default_host_matches_windows)
    #[must_use]
    pub(crate) const fn is_programmed(&self) -> bool {
        self.program.is_some()
    }

    /// 次に描く図形の角を、頂点 `corners` 番にする。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、角が替わる @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn hold(&mut self, corners: &[usize]) {
        for program in self.program.as_mut_slice() {
            program.corners.clear();
            program.corners.extend_from_slice(corners);
        }
    }

    /// 次に描く図形の平らな色を、頂点 `vertex` 番のものにする。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、頂点が替わる @test(sake::guests gl2fixed::the_default_host_matches_windows)
    pub(crate) fn provoke(&mut self, vertex: usize) {
        for program in self.program.as_mut_slice() {
            program.provoking = vertex;
        }
    }

    /// 次に描く図形の表裏を `front` にする。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、表裏が替わる @test(sake::guests gl2coord::the_default_host_matches_windows)
    pub(crate) fn turned(&mut self, front: bool) {
        for program in self.program.as_mut_slice() {
            program.front = front;
        }
    }

    /// プログラムで書くなら、次に描く図形の重みの平面を決める。
    ///
    /// # 契約
    /// - 後: プログラムで書くときだけ、平面が替わる @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn weigh(&mut self, plane: impl FnOnce() -> Sheeted) {
        let made = self.program.is_some().then(plane);
        for (program, made) in self.program.as_mut_slice().iter_mut().zip(made) {
            program.plane = made;
        }
    }

    /// 検査の前の画素を、画素の段を待つ列に入れる。
    pub(super) fn queue(&mut self, fragment: &Fragment, keeps: Keeps) {
        let mut full = false;
        for program in self.program.as_mut_slice() {
            full = program.wait(fragment, keeps);
        }
        if full {
            self.flush();
        }
    }

    /// 待っている画素を、画素の段に通して書く。
    ///
    /// # 契約
    /// - 後: 待っている画素は無い。捨てられた画素は書かない。色は画素の段の色を 0 から 1 に止めたもので、アルファには図形の掛かる割合を掛ける @test(sake::guests gl2draw::the_default_host_matches_windows)
    pub(crate) fn flush(&mut self) {
        let mut shaded = Vec::new();
        for program in self.program.as_mut_slice() {
            shaded = program.shade_waiting();
        }
        for ((fragment, keeps), color) in shaded {
            let Some(color) = color else { continue };
            let [red, green, blue, alpha] = color.map(|part| part.clamp(0.0, 1.0));
            let [.., covered] = fragment.color;
            // 割合の重みで混ぜる図形と、成分の倍率を掛けた色の図形は、割合を倍率の形で持つ。
            let scaled = |color: [f32; 4]| {
                let ([r, g, b, a], [x, y, z, w]) = (color, self.scales);
                [r * x, g * y, b * z, a * w]
            };
            let [.., alpha_scale] = self.scales;
            let (color, rounding) = match fragment.rounding {
                Rounding::Weighted(weight) => (scaled([red, green, blue, alpha]), Rounding::Weighted(weight)),
                Rounding::Scaled => ([red, green, blue, alpha * (covered / alpha_scale)], Rounding::Program),
                Rounding::Nearest | Rounding::Half | Rounding::Image | Rounding::Span | Rounding::Floor | Rounding::Program => ([red, green, blue, alpha * covered], Rounding::Program),
            };
            self.write(&Fragment { color, rounding, ..fragment }, keeps);
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::mixed;

    proptest! {
        #[test]
        fn values_mix_by_the_weights(rows in proptest::collection::vec(proptest::collection::vec(-8i8..8, 3), 1..4), shared in -8i8..8) {
            let rows: Vec<Vec<f32>> = rows.into_iter().map(|row| row.into_iter().map(f32::from).collect()).collect();
            let corners = || rows.iter().map(Vec::as_slice);
            // 一つの角の重みが 1 なら、その角の値。
            for (at, row) in rows.iter().enumerate() {
                let weights = [u8::from(at == 0), u8::from(at == 1 && rows.len() == 3)].map(f32::from);
                if at.saturating_add(1) == rows.len() {
                    prop_assert_eq!(&mixed(corners(), [0.0; 2]), row);
                } else {
                    prop_assert_eq!(&mixed(corners(), weights), row);
                }
            }
            let same = [f32::from(shared); 3];
            prop_assert_eq!(mixed(rows.iter().map(|_| same.as_slice()), [0.25, 0.5]), same.to_vec());
        }
    }
}
