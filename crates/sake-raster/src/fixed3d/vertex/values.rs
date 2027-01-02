//! 頂点の補間する値の並び。

use crate::fixed3d::Generation;
use super::*;

/// 補間する値の数: 奥行、同次の座標の逆数、色、反射の色、段ごとの座標の横・縦・割る値、段ごとの座標の三つ目と四つ目の成分、霧の割合。
pub(super) const COUNT: usize = 51;

/// 遠近で割る値の始まり。
pub(super) const NEAR: usize = 2;

/// 段の座標の始まり。
pub(super) const SETS: usize = 10;

/// 段の座標の三つ目の成分の始まり。
pub(super) const THIRDS: usize = SETS + 3 * STAGES;

/// 段の座標の四つ目の成分の始まり。
pub(super) const FOURTHS: usize = THIRDS + STAGES;

/// 頂点の持つ値の一揃い。その平面も同じ形で持つ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::fixed3d) struct Values<T = f32>([T; COUNT]);

impl Values {
    /// 奥行と同次の座標の逆数 `near`、霧の割合 `fog`、色と反射の色 `colors`、段ごとの座標の一揃い。
    ///
    /// # 契約
    /// - 後: 渡した値を持つ一揃い @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_values)
    pub(in crate::fixed3d) fn new((z, rhw): (f32, f32), fog: f32, (diffuse, specular): (Rgba, Rgba), sets: [Read; STAGES]) -> Self {
        let mut made = [0.0; COUNT];
        let planar = sets.into_iter().flat_map(|[u, v, q, _, _]| [u, v, q]);
        let thirds = sets.into_iter().map(|[_, _, _, third, _]| third);
        let fourths = sets.into_iter().map(|[_, _, _, _, fourth]| fourth);
        let parts = [z, rhw].into_iter().chain(diffuse).chain(specular).chain(planar).chain(thirds).chain(fourths).chain([fog]);
        for (place, value) in made.iter_mut().zip(parts) {
            *place = value;
        }
        Values(made)
    }

    /// 遠近で割る値だけに `rhw` を掛けた一揃い。
    ///
    /// # 契約
    /// - 後: 奥行と同次の座標の逆数は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn weighed(mut self, rhw: f32) -> Self {
        for value in self.0.iter_mut().skip(NEAR) {
            *value *= rhw;
        }
        self
    }

    /// 遠近で割る値だけを `rhw` で割った一揃い。
    ///
    /// # 契約
    /// - 後: 奥行と同次の座標の逆数は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn divided(mut self, rhw: f32) -> Self {
        for value in self.0.iter_mut().skip(NEAR) {
            *value /= rhw;
        }
        self
    }

    /// 色と反射の色を、世代 `generation` の 8 ビットの値にした一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn rounded(mut self, generation: Generation) -> Self {
        for value in self.0.iter_mut().skip(NEAR).take(SETS.saturating_sub(NEAR)) {
            *value = share(generation.stored(*value));
        }
        self
    }

    /// 奥行を `depth`、同次の座標の逆数を `rhw` に替えた一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) const fn set_at(mut self, depth: f32, rhw: f32) -> Self {
        let [z, place, ..] = &mut self.0;
        *z = depth;
        *place = rhw;
        self
    }

    /// 色を `diffuse` に替えた一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn colored(mut self, diffuse: Rgba) -> Self {
        for (place, value) in self.0.iter_mut().skip(NEAR).zip(diffuse) {
            *place = value;
        }
        self
    }

    /// どの段の座標も `place` に替えた一揃い。
    ///
    /// # 契約
    /// - 後: 他の値は変わらず、割る値は 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn spread_over(mut self, [u, v]: [f32; 2]) -> Self {
        for (place, value) in self.0.iter_mut().skip(SETS).zip([[u, v, 1.0]; STAGES].into_iter().flatten()) {
            *place = value;
        }
        self
    }

    /// 巻く向きの印 `wraps` (段ごとの D3DRS_WRAP0 の語) のある座標を、形の一つ目の頂点 `first` の座標の近くへ動かした一揃い。
    ///
    /// # 契約
    /// - 後: 差が半分を越える座標だけ、近づく向きへ 1 動く。二度は動かない @test(sake::guests d3d8light::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn wound(mut self, first: &Self, wraps: &[u32; STAGES]) -> Self {
        let sets = self.0.iter_mut().skip(SETS).zip(first.0.iter().skip(SETS));
        let lanes = wraps.iter().flat_map(|wrap| [wrap & 1, wrap & 2, 0]);
        for ((value, first), wraps) in sets.zip(lanes) {
            let far = *value - first;
            if wraps != 0 && far > 0.5 {
                *value -= 1.0;
            } else if wraps != 0 && far < -0.5 {
                *value += 1.0;
            }
        }
        self
    }

    /// 二つの一揃いの、同じ値どうしの `join`。
    ///
    /// # 契約
    /// - 後: 値ごとの答え @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn joined<F: Fn(f32, f32) -> f32>(&self, other: &Self, join: F) -> Self {
        let mut made = *self;
        for (value, other) in made.0.iter_mut().zip(other.0) {
            *value = join(*value, other);
        }
        made
    }

    /// 三つの一揃いの、同じ値の三つ組の `make`。
    ///
    /// # 契約
    /// - 後: 値ごとの答え @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn gathered<T: Copy + Default, F: Fn([f32; 3]) -> T>([a, b, c]: [&Self; 3], make: F) -> Values<T> {
        let mut made = [T::default(); COUNT];
        for (place, ((a, b), c)) in made.iter_mut().zip(a.0.iter().zip(b.0).zip(c.0)) {
            *place = make([*a, b, c]);
        }
        Values(made)
    }
}

impl<T: Copy + Default> Values<T> {
    /// 奥行。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(in crate::fixed3d) const fn depth(&self) -> T {
        let [z, ..] = self.0;
        z
    }

    /// 同次の座標の逆数。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(in crate::fixed3d) const fn rhw(&self) -> T {
        let [_, rhw, ..] = self.0;
        rhw
    }

    /// 色。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(in crate::fixed3d) const fn diffuse(&self) -> Rgba<T> {
        let [_, _, red, green, blue, alpha, ..] = self.0;
        [red, green, blue, alpha]
    }

    /// 反射の色。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(in crate::fixed3d) const fn specular(&self) -> Rgba<T> {
        let [_, _, _, _, _, _, red, green, blue, alpha, ..] = self.0;
        [red, green, blue, alpha]
    }

    /// 段 `stage` の座標の横・縦・割る値。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値。無い段は既定の値 @kani(fixed3d_values)
    pub(in crate::fixed3d) fn coordinates_of(&self, stage: usize) -> [T; 3] {
        let sets = self.0.get(SETS..THIRDS).map(|values| values.as_chunks::<3>().0);
        sets.and_then(|sets| sets.get(stage)).copied().absent_default(Absent::PastEnd)
    }

    /// 段 `stage` の座標の三つ目の成分。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値。無い段は既定の値 @kani(fixed3d_values)
    pub(in crate::fixed3d) fn third_of(&self, stage: usize) -> T {
        let thirds = self.0.get(THIRDS..).and_then(<[T]>::first_chunk::<STAGES>);
        thirds.and_then(|thirds| thirds.get(stage)).copied().absent_default(Absent::PastEnd)
    }

    /// 段 `stage` の座標の四つ目の成分。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値。無い段は既定の値 @kani(fixed3d_values)
    pub(in crate::fixed3d) fn fourth_of(&self, stage: usize) -> T {
        let fourths = self.0.get(FOURTHS..).and_then(<[T]>::first_chunk::<STAGES>);
        fourths.and_then(|fourths| fourths.get(stage)).copied().absent_default(Absent::PastEnd)
    }

    /// 霧の掛からない割合。
    ///
    /// # 契約
    /// - 後: 作るときに渡した値 @kani(fixed3d_values)
    pub(in crate::fixed3d) const fn fog(&self) -> T {
        let [.., fog] = self.0;
        fog
    }
}
