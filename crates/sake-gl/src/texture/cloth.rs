//! 描く画素にテクスチャを貼る (kikizake の opengl の tex-draw-*・tex-open-prim-*・tex-open-more-*、Windows 実機)。

use crate::frame::pen::Figure;
use crate::enable::Cap;
use crate::format::Format;
use crate::frame::indexed;
use crate::light::Scales;
use crate::number::{narrow, real};
use crate::shape::corner::zip;
use crate::state::Groups;
use crate::texture::Target;
use crate::texture::blend::Env;
use crate::texture::object::{Object, Params};
use crate::texture::weave::Weave;

/// 画素の座標 (横・縦と、割る数) と、右と上の画素への変わり方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coords {
    /// 座標。
    pub at: [f32; 3],
    /// 右の画素への変わり方。
    pub across: [f32; 3],
    /// 上の画素への変わり方。
    pub up: [f32; 3],
}

/// 画素に貼る所と、合わせた後に残る霧の割合。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worn {
    /// 貼る所。
    pub coords: Coords,
    /// 霧に残る色の割合 (霧が無ければ `None`)。
    pub left: Option<f32>,
}

impl Coords {
    /// 画素ごとに変わらない座標 `coords`。
    ///
    /// # 契約
    /// - 後: 奥の座標は使わない @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub const fn still([s, t, _, q]: [f32; 4]) -> Coords {
        Coords { at: [s, t, q], across: [0.0; 3], up: [0.0; 3] }
    }

    /// 大きさ `size` の画像での、一画素あたりの画素の数の二乗。
    ///
    /// # 契約
    /// - 後: 右と左、上と下の差の半分の長さの、大きい方の二乗。割る数が 0 なら 0 @test(sake-gl texture::cloth::tests::shrunk_images_come_from_their_levels)
    pub(super) fn rate(&self, [wide, high]: [f32; 2]) -> f32 {
        let [s, t, q] = self.at;
        if q == 0.0 {
            return 0.0;
        }
        let along = |[ds, dt, dq]: [f32; 3]| {
            let (before, after) = (1.0 / (q - dq), 1.0 / (q + dq));
            let across = ((s + ds) * after - (s - ds) * before) * wide;
            let up = ((t + dt) * after - (t - dt) * before) * high;
            up * up + across * across
        };
        along(self.across).max(along(self.up)) * 0.25
    }
}

/// 貼るテクスチャと、合わせ方。
#[derive(Clone, Debug)]
pub struct Cloth<'a> {
    /// 段の並び。
    weave: Weave<'a>,
    /// 合わせ方。
    env: Env,
    /// 成分の倍率。
    scales: Scales,
    /// 倍率を掛けた霧の色。
    fog: [f32; 4],
}

impl<'a> Cloth<'a> {
    /// 今の値 `groups` で貼る、面の形式 `format` のもの。`find` は種類ごとの、今のテクスチャと値。
    ///
    /// # 契約
    /// - 拒む: 色の番号の面と、入っているテクスチャの段が揃っていないときは `None`
    /// - 後: 二次元が入っていれば二次元、一次元だけなら一次元 @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    pub fn new(format: Format, groups: &Groups, find: impl Fn(Target) -> (&'a Object, Params)) -> Option<Cloth<'a>> {
        let is_on = [Cap::Texture2d, Cap::Texture1d].into_iter().any(|cap| groups.enables.has(cap));
        if indexed(format) || !is_on {
            return None;
        }
        let target = Cloth::target(groups);
        let (scales, (object, params)) = (Scales::drawn(format), find(target));
        Some(Cloth { weave: Weave::new(object, params)?, env: groups.env, scales, fog: zip(groups.fog.color, scales.get(), |color, scale| color * scale) })
    }

    /// 今の値 `groups` で貼る種類。
    ///
    /// # 契約
    /// - 後: 二次元が入っていれば二次元、他は一次元 @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub const fn target(groups: &Groups) -> Target {
        if groups.enables.has(Cap::Texture2d) { Target::Plane } else { Target::Line }
    }

    /// 貼っても色が変わらないか ([`Env::leaves`])。
    ///
    /// # 契約
    /// - 後: 貼る段の形式で決まる @test(sake-gl texture::cloth::tests::environments_follow_the_table)
    #[must_use]
    pub const fn leaves(&self) -> bool {
        self.env.leaves(self.weave.first().looks().internal.base)
    }

    /// 倍率を掛けた色 `color` に、`worn` の所のテクスチャを合わせ、残る割合の霧を掛けた色。
    ///
    /// # 契約
    /// - 後: 割る数が 0 の座標は (0, 0) の色。霧はアルファを変えない。色を変えない組の画像には霧を掛けない @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub fn dressed(&self, color: [f32; 4], &Worn { coords, left }: &Worn, figure: Figure) -> [f32; 4] {
        let looks = self.weave.first().looks();
        let [s, t, q] = coords.at;
        let texel = if q == 0.0 {
            self.weave.sample(0.0, 0.0, 0.0)
        } else {
            let inverse = 1.0 / q;
            let size = looks.inner().map(|length| narrow(real(i64::from(length))));
            self.weave.sample(s * inverse, t * inverse, if self.weave.depends_on_rate() { coords.rate(size) } else { 0.0 })
        };
        let color = self.env.over(looks.internal.base, color, texel, self.scales, figure);
        // GDI Generic は、テクスチャが色を変えない画像には霧も掛けない。
        let Some(left) = left.filter(|_| figure != Figure::Image || !self.leaves()) else { return color };
        let ([red, green, blue, _], [.., alpha]) = (zip(color, self.fog, |color, fog| left * color + (1.0 - left) * fog), color);
        [red, green, blue, alpha]
    }
}

#[cfg(test)]
mod tests;
