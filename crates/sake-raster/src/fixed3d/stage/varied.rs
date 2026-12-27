//! 段が画素ごとに読む補間した値と、画素シェーダーへの渡し方。

use super::*;

/// 画素の値の元: 頂点の値を画素へ補間したもの。
pub(in crate::fixed3d) trait Varied {
    /// 奥行。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn depth(&self) -> f32;

    /// カメラからの隔たり (同次の座標)。
    ///
    /// # 契約
    /// - 後: 補間した逆数の逆数 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn distance(&self) -> f32;

    /// 頂点の色。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn diffuse(&self) -> Rgba;

    /// 頂点の反射の色。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn specular(&self) -> Rgba;

    /// 霧の掛からない割合。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn fog(&self) -> f32;

    /// 段 `stage` のテクスチャの座標。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn coordinates(&self, stage: usize) -> [f64; 2];

    /// 段 `stage` の座標の三つ目の成分。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8psdep::the_default_host_matches_windows)
    fn third(&self, stage: usize) -> f32;

    /// 段 `stage` の座標の四つ目の成分。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8ps14::the_default_host_matches_windows)
    fn fourth(&self, stage: usize) -> f32;

    /// 段 `stage` のテクスチャの座標の足跡。
    ///
    /// # 契約
    /// - 後: 右と下の画素への座標の変化 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn footprint(&self, stage: usize) -> Footprint;

    /// 段 `stage` の立方体の向きの、足跡を量る三つの画素 (元・右・下) の値。
    ///
    /// # 契約
    /// - 後: 画素の向き @test(sake::guests d3d8cube::the_default_host_matches_windows)
    fn around(&self, stage: usize) -> [[f32; 3]; 3];
}

/// 画素シェーダーの読む、一画素の段の値。
pub(super) struct Pixel<'a, V> {
    pub(super) input: &'a V,
    pub(super) stages: &'a [Stage<'a>; STAGES],
    pub(super) sums: Sums,
    /// phase と段ごとの、刻みで持つ成分。
    pub(super) kept: [[u8; SAMPLERS]; 2],
}

impl<V: Varied> Inputs for Pixel<'_, V> {
    fn coordinates(&self, stage: usize) -> [f32; 3] {
        let [u, v] = self.input.coordinates(stage).map(narrow);
        [u, v, self.input.third(stage)]
    }

    fn raw(&self, set: usize) -> [f32; 4] {
        let [u, v, w] = self.coordinates(set);
        [u, v, w, self.input.fourth(set)]
    }

    fn sample(&self, phase: usize, stage: usize, place: Place) -> Rgba {
        let [u, v] = self.input.coordinates(stage);
        let at = match place {
            Place::Own => [u, v],
            Place::Moved([du, dv]) => [u + du, v + dv],
            Place::At(at) => at,
        };
        let texture = self.stages.get(stage).and_then(|stage| stage.texture.as_ref());
        // テクスチャの無い段の標本。
        let kept = self.kept.get(phase).and_then(|phase| phase.get(stage)).copied().absent_default(Absent::PastEnd);
        texture
            .map(|texture| {
                let sample = |sums| texture.sample(at, || self.input.footprint(stage), sums);
                match kept {
                    0 => sample(self.sums),
                    0xF => sample(Sums::Kept),
                    _ => {
                        let mut merged = sample(self.sums);
                        for (lane, (slot, fine)) in merged.iter_mut().zip(sample(Sums::Kept)).enumerate() {
                            if kept >> lane & 1 != 0 {
                                *slot = fine;
                            }
                        }
                        merged
                    }
                }
            })
            .absent(Absent::Windows("d3d8ps"), [1.0; 4])
    }

    fn bump(&self, stage: usize) -> ([f32; 4], [f32; 2]) {
        self.stages.get(stage).map(|stage| (stage.bump, stage.luminance)).absent_default(Absent::PastEnd)
    }
}
