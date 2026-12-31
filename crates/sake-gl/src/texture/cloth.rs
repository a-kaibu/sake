//! 描く画素にテクスチャを貼る (kikizake の opengl の tex-draw-*・tex-open-prim-*・tex-open-more-*、Windows 実機)。

use sake_num::{Absent, OrAbsent as _};

use crate::frame::pen::Figure;
use crate::frame::pen::programmed::Rows;
use crate::enable::{Cap, Enables};
use crate::format::{Depth, Format};
use crate::frame::indexed;
use crate::light::Scales;
use crate::names::{Compare, DestFactor, HintMode, HintTarget, Shade, Side, SourceFactor};
use crate::number::{narrow, octet, real, unsigned, whole};
use crate::shape::corner::zip;
use crate::state::{Groups, Unit};
use crate::texture::Target;
use crate::texture::blend::{Blend, Env};
use crate::texture::direct::Direct;
use crate::texture::level::{Base, Keep};
use crate::texture::object::{Grow, Object, Params, Shrink, Wrap};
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
    /// 座標を割る数の逆数を掛けずに、直接割るか (滑らかな三角形)。
    pub direct: bool,
}

/// 文脈に残る、座標の右と上の画素への変わり方。塗る三角形と線の準備が書き換え、線と滑らかな三角形の段の選び方が読む。
#[derive(Clone, Copy, Debug, Default, PartialEq, sake_save::Save)]
pub struct Slopes {
    /// 右の画素への、横・縦・割る数の変わり方。
    pub across: [f32; 3],
    /// 上の画素への、横・縦・割る数の変わり方。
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
        Coords { at: [s, t, q], across: [0.0; 3], up: [0.0; 3], direct: false }
    }

    /// 丸い点の画素の座標。実機は割る数で割らずに拾う。
    ///
    /// # 契約
    /// - 後: 割る数は使わない @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub const fn undivided([s, t, ..]: [f32; 4]) -> Coords {
        Coords::still([s, t, 0.0, 1.0])
    }

    /// この画素から右と上へ `offset` 画素の所の、割る数で割った座標。割る数が 0 なら (0, 0)。
    ///
    /// # 契約
    /// - 後: 変わり方を掛けて足した座標を割った値 @test(sake::guests gl2round::the_default_host_matches_windows)
    fn divided(&self, [right, above]: [f32; 2]) -> [f32; 2] {
        let [s, t, q] = [0, 1, 2].map(|part| {
            let pick = |values: [f32; 3]| values.get(part).copied().absent(Absent::PastEnd, 0.0);
            pick(self.at) + pick(self.across) * right + pick(self.up) * above
        });
        if q == 0.0 { [0.0; 2] } else { [s / q, t / q] }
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

/// 座標の差 `to - from`。
fn apart([x, y]: [f32; 2], [left, top]: [f32; 2]) -> [f32; 2] {
    [x - left, y - top]
}

/// 貼る画素の所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// 窓の列。
    pub x: u32,
    /// 窓の行 (下から)。
    pub y: u32,
    /// 描く面の高さ。
    pub height: u32,
}

/// 32 ビットの面の、整数で計算する速い道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    /// 掛ける。滑らかな色は半分を足して丸める。
    Times {
        /// 滑らかな色か。
        smooth: bool,
    },
    /// 255 を掛けて 256 で割る (ディザが入っているときの置き換え)。
    Whole,
    /// そのまま置き換える。
    Copy,
}

impl Quick {
    /// 倍率を掛けた色 `color` と、テクスチャのバイト `texel` の成分。
    ///
    /// # 契約
    /// - 後: 16 ビットの小数の色のバイトとの積の、上のバイト @test(sake-gl texture::cloth::tests::quick_spans_multiply_bytes) @kani(gl_texture_quick)
    pub(super) fn channel(self, color: f32, texel: u8) -> u8 {
        let fine = whole((f64::from(color) * 65536.0).trunc());
        let part = match self {
            Quick::Times { smooth } => (fine.saturating_add(if smooth { 0x80 } else { 0 }) >> 16) & 0xff,
            Quick::Whole => 0xff,
            Quick::Copy => 0x100,
        };
        let [_, high, ..] = part.saturating_mul(i64::from(texel)).to_le_bytes();
        high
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
    /// 混ぜるか。
    blends: bool,
    /// ドライバーのある機械の標本 (そうでない文脈と、8 ビットで持たない内部形式は `None`)。
    direct: Option<Direct>,
    /// 画面に出さないフレームバッファーに描くか (画素の組の行の切り方が変わる)。
    offscreen: bool,
    /// このテクスチャの座標を持つ単位の番号。
    pub(crate) unit: usize,
}

impl<'a> Cloth<'a> {
    /// 今の値 `groups` で貼る、面の形式 `format` のもの。`find` は種類ごとの、今のテクスチャと値。
    ///
    /// # 契約
    /// - 拒む: 色の番号の面と、入っているテクスチャの段が揃っていないときは `None`
    /// - 後: 二次元が入っていれば二次元、一次元だけなら一次元 @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    pub fn new(format: Format, groups: &Groups, (unit, own): (usize, &Unit), find: impl Fn(Target) -> (&'a Object, Params)) -> Option<Cloth<'a>> {
        let is_on = [Cap::Texture2d, Cap::Texture1d].into_iter().any(|cap| own.enables.has(cap));
        if indexed(format) || !is_on {
            return None;
        }
        let target = Cloth::target(own.enables);
        let (scales, (object, params)) = (Scales::drawn(format), find(target));
        let fog = zip(groups.fog.color, scales.get(), |color, scale| color * scale);
        let weave = Weave::new(object, params)?;
        let direct = if groups.exact { weave.direct() } else { None };
        Some(Cloth { weave, env: own.env, scales, fog, blends: groups.enables.has(Cap::Blend), direct, offscreen: false, unit })
    }

    /// 画面に出さない面に描くものにする。
    pub(crate) const fn onto(&mut self, offscreen: bool) {
        self.offscreen = offscreen;
    }

    /// 今の値 `groups` で貼る種類。
    ///
    /// # 契約
    /// - 後: 二次元が入っていれば二次元、他は一次元 @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub const fn target(enables: Enables) -> Target {
        if enables.has(Cap::Texture2d) { Target::Plane } else { Target::Line }
    }

    /// 形に貼ると頂点のアルファを 0 にするか。混ぜるときは、0 にしない ([`Env::drops`])。
    ///
    /// # 契約
    /// - 後: 貼るテクスチャの成分と混ぜの有無で決まる @test(sake-gl texture::cloth::tests::replacing_without_alpha_drops_it_unless_blending)
    #[must_use]
    const fn drops(&self) -> bool {
        !self.blends && self.env.drops(self.weave.base())
    }

    /// 貼っても色が変わらないか ([`Env::leaves`])。
    ///
    /// # 契約
    /// - 後: 貼る段の形式で決まる @test(sake-gl texture::cloth::tests::environments_follow_the_table)
    #[must_use]
    pub const fn leaves(&self) -> bool {
        self.env.leaves(self.weave.base())
    }

    /// 倍率を掛けた色 `color` に、`worn` の所のテクスチャを合わせ、残る割合の霧を掛けた色。
    ///
    /// # 契約
    /// - 後: 割る数が 0 の座標は (0, 0) の色。霧はアルファを変えない。色を変えない組の画像には霧を掛けない @test(sake-gl texture::cloth::tests::cloths_dress_their_fragments)
    #[must_use]
    pub(crate) fn dressed(&self, color: [f32; 4], &Worn { coords, left }: &Worn, figure: Figure, spot: Spot) -> [f32; 4] {
        let looks = self.weave.first().looks();
        let [s, t, q] = coords.at;
        let texel = if let Some(direct) = &self.direct {
            direct.sample(coords.divided([0.0; 2]), self.steps(&coords, spot))
        } else if q == 0.0 {
            self.weave.sample(0.0, 0.0, 0.0)
        } else {
            let inverse = 1.0 / q;
            let size = looks.inner().map(|length| narrow(real(i64::from(length))));
            let [s, t] = if coords.direct { [s / q, t / q] } else { [s * inverse, t * inverse] };
            self.weave.sample(s, t, if self.weave.depends_on_rate() { coords.rate(size) } else { 0.0 })
        };
        let [red, green, blue, held] = self.env.over(self.weave.base(), color, texel, self.scales);
        let color = [red, green, blue, if self.drops() && figure != Figure::Image { 0.0 } else { held }];
        // GDI Generic は、テクスチャが色を変えない画像には霧を掛けず、形には角の色に掛ける (貼らないのと同じ)。
        let Some(left) = left.filter(|_| !self.leaves()) else { return color };
        let ([red, green, blue, _], [.., alpha]) = (zip(color, self.fog, |color, fog| left * color + (1.0 - left) * fog), color);
        [red, green, blue, alpha]
    }

    /// 画素 `spot` を含む画素の組の、左上の画素から右と下の隣への座標の差。
    ///
    /// # 契約
    /// - 後: 座標の変わらない画素は差が無い @test(sake::guests gl2round::the_default_host_matches_windows)
    fn steps(&self, coords: &Coords, Spot { x, y, height }: Spot) -> [[f32; 2]; 2] {
        let rows = if self.offscreen { Rows::Ascending } else { Rows::Flipped { height } };
        let ([first, right, below, _], _) = rows.quad(x, y);
        let [first, right, below] = [first, right, below].map(|offset| coords.divided(offset));
        [right, below].map(|to| apart(to, first))
    }

    /// 多角形を描く速い道。
    ///
    /// # 契約
    /// - 拒む: 全ての画素の検査と、混ぜ方・霧・少ないビットの面・アルファのある面・最も近い一つでない見つけ方では `None`
    /// - 後: 合わせ方とディザで決まる @test(sake-gl texture::cloth::tests::quick_spans_multiply_bytes)
    #[must_use]
    pub(crate) fn quick(&self, format: Format, groups: &Groups) -> Option<Quick> {
        let (has, looks, params) = (|cap: Cap| groups.enables.has(cap), self.weave.first().looks(), self.weave.params());
        let tested = [Cap::AlphaTest, Cap::StencilTest, Cap::ColorLogicOp, Cap::PolygonStipple, Cap::Fog].into_iter().any(has);
        let written = !groups.color.mask.contains(&0) && groups.color.draw != Side::FrontAndBack && (!has(Cap::DepthTest) || groups.depth.write != 0);
        let [(red, _), (green, _), (blue, _)] = format.channels();
        let whole = [red, green, blue] == [8; 3] && format.alpha_bits() == 0;
        let plain = params.shrink == Shrink::Nearest && params.grow == Grow::Nearest && params.wrap == [Wrap::Repeat; 2] && looks.border == 0 && looks.internal.keep == Keep::Bytes;
        let blended = !has(Cap::Blend) || !groups.color.modern.is_extended() && groups.color.blend == (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha);
        let deep = !has(Cap::DepthTest) || (matches!(groups.depth.compare, Compare::Less | Compare::Lequal) && format.depth == Depth::Bits16);
        if groups.exact || tested || !(written && whole && plain && blended) || (!deep && groups.hints.get(HintTarget::PerspectiveCorrection) == HintMode::Nicest) {
            return None;
        }
        match self.env.mode {
            Blend::Modulate => Some(Quick::Times { smooth: groups.shade != Shade::Flat }),
            Blend::Decal if self.weave.base() == Base::Rgba => None,
            Blend::Replace | Blend::Decal => Some(if has(Cap::Dither) { Quick::Whole } else { Quick::Copy }),
            Blend::Mix | Blend::Add => None,
        }
    }

    /// 速い道 `quick` の、倍率を掛けた色 `color` と座標 `coords` の画素のバイト。
    ///
    /// # 契約
    /// - 後: 座標は割らずに、最も近い一つの画素を四捨五入したバイトで合わせる @test(sake-gl texture::cloth::tests::quick_spans_multiply_bytes)
    #[must_use]
    pub(crate) fn rushed(&self, quick: Quick, [red, green, blue, alpha]: [f32; 4], coords: &Coords) -> [u8; 4] {
        let [s, t, _] = coords.at;
        let [a, b, c, d] = self.weave.on(self.weave.first(), false, s, t).map(|part| octet(unsigned(part.mul_add(255.0, 0.5))));
        [quick.channel(red, a), quick.channel(green, b), quick.channel(blue, c), quick.channel(alpha, d)]
    }
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;
