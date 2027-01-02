//! 四つの画素の線形の標本を一度に取る。一画素ずつの [`Texture::linear_sample`] と同じ値。

use wide::{f32x4, f64x4, i32x4};

use super::*;
use sake_num::{Absent, OrAbsent as _};

/// 四つの画素の線形の標本を一度に取れるテクスチャ。[`Texture::four`] だけが作る。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Four<'a, 't> {
    /// テクスチャ。
    texture: &'a Texture<'t>,
    /// 画素の語に立てるビット。
    opaque: u32,
}

impl<'t> Texture<'t> {
    /// 四画素ずつ標本を取れるなら、その読み方。
    ///
    /// # 契約
    /// - 拒む: 一番大きい段の線形でないか、4 バイトの 8 ビットの色の形式でないか、縁の色を読むか、カラーキーがあるか、座標の丸めが Direct3D 7 なら `None`
    /// - 後: 読み方 @test(four_samples_are_the_samples_taken_one_by_one)
    pub(in crate::fixed3d) fn four<'a>(&'a self) -> Option<Four<'a, 't>> {
        let fits = self.single() == Some(Single::Linear) && self.format.sums_whole() && !self.address.contains(&Address::Border) && self.key.is_none() && self.subtexel != Generation::Seven;
        let opaque = self.format.opaque_word()?;
        fits.then_some(Four { texture: self, opaque })
    }
}

impl Four<'_, '_> {
    /// 四つの画素の座標 `at` の標本。赤・緑・青・アルファの順で、それぞれ四画素分。
    ///
    /// # 契約
    /// - 後: 各画素が [`Texture::linear_sample`] の値 @test(four_samples_are_the_samples_taken_one_by_one)
    pub(in crate::fixed3d) fn sample(&self, [u, v]: [f64x4; 2], sums: Sums) -> [f32x4; 4] {
        let texture = self.texture;
        let level = &texture.level;
        let [across, down] = texture.address;
        let (width, height) = (i32::from(level.width), i32::from(level.height));
        // 前のテクセルの番号と、次のテクセルの重み ([`STEPS`] が全て)。[`step`] と同じ順: 単精度へ丸めて 0.5 を引き、切り捨てる。
        let split = |at: f64x4, size: i32| {
            let [a, b, c, d] = (at * f64x4::splat(f64::from(size))).to_array().map(|value| f64::from(crate::single::narrow(value) - 0.5));
            let at = f64x4::from([a, b, c, d]);
            let whole = at.floor();
            let part = (at - whole) * f64x4::splat(f64::from(STEPS));
            (whole.to_array().map(floor_i32), part.to_array().map(floor_i32))
        };
        let ((columns, right), (rows, below)) = (split(u, width), split(v, height));
        let mut texels = [[0i32; 4]; 4];
        let mut weights = [[0i32; 4]; 4];
        for lane in 0..4 {
            let at = |all: [i32; 4]| all.get(lane).copied().absent(Absent::PastEnd, 0);
            let (left, far, top, low) = (at(columns), at(right).unsigned_abs(), at(rows), at(below).unsigned_abs());
            let steps = STEPS.unsigned_abs();
            let (near, above) = (steps.saturating_sub(far), steps.saturating_sub(low));
            let column = |index: i32| host_len(across.index(index, width).absent(Absent::PastEnd, 0).unsigned_abs()).wrapping_mul(4);
            let row = |index: i32| host_len(down.index(index, height).absent(Absent::PastEnd, 0).unsigned_abs()).wrapping_mul(level.pitch);
            let (first, second) = (column(left), column(left.saturating_add(1)));
            let (upper, lower) = (row(top), row(top.saturating_add(1)));
            // 段のバイトが足りない画素は、一画素ずつと同じ縁の色。
            let texel = |start: usize| level.texels.get(start..).and_then(|rest| rest.first_chunk::<4>()).map(|raw| u32::from_le_bytes(*raw) | self.opaque).absent(Absent::PastEnd, texture.border);
            let four = [texel(upper.wrapping_add(first)), texel(upper.wrapping_add(second)), texel(lower.wrapping_add(first)), texel(lower.wrapping_add(second))];
            let weight = [near.saturating_mul(above), far.saturating_mul(above), near.saturating_mul(low), far.saturating_mul(low)];
            for ((texels, weights), (value, by)) in texels.iter_mut().zip(weights.iter_mut()).zip(four.into_iter().zip(weight)) {
                if let (Some(texel), Some(slot)) = (texels.get_mut(lane), weights.get_mut(lane)) {
                    // 語は符号付きで持つ。下の桁を取り出す前のシフトで符号が広がっても、マスクで落ちる。重みは 1024 以下。
                    (*texel, *slot) = (value.cast_signed(), by.cast_signed());
                }
            }
        }
        let [a, b, c, d] = texels.map(i32x4::from);
        let [wa, wb, wc, wd] = weights.map(i32x4::from);
        let byte = i32x4::splat(0xFF);
        let channel = |shift: i32| {
            let sum = ((a >> shift) & byte) * wa + ((b >> shift) & byte) * wb + ((c >> shift) & byte) * wc + ((d >> shift) & byte) * wd;
            // 全ての重みは 1024。[`Sums::share`] と同じ切り捨て。
            let (kept, unit) = match sums {
                Sums::Floored => (sum >> 10_i32, 1.0),
                Sums::Kept => (sum >> 3_i32, 128.0),
            };
            // 和は 255 × 1024 以下なので、単精度への変換はそのままの値。符号無しの変換は、opt-level 1 の wasm で
            // LLVM が命令を選べずに落ちる (profile collate のビルド)。
            kept.round_float() / f32x4::splat(unit) / f32x4::splat(255.0)
        };
        [channel(16), channel(8), channel(0), channel(24)]
    }
}

#[cfg(test)]
mod tests;
