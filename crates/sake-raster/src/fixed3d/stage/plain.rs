//! 画素ごとの解読が要らない段の並び。三角形の前に一度解いて、画素の繰り返しを形ごとに分ける。

use super::*;

/// 画素ごとに変わらない形に解けた段の並び。どれも画素を捨てず、奥行を書かない。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) enum Plain<'a> {
    /// テクスチャを読まず、頂点の色と定数の色から画素の色を作る。
    Vertex(Shaded),
    /// テクスチャの色に頂点の色を掛ける一段 ([`Modulate`])。
    Modulated(Modulated<'a>),
}

/// テクスチャを読まない手順の、画素の色の作り方。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Shaded {
    /// 段の読み方。
    stage: Unsampled,
    /// D3DRS_TEXTUREFACTOR の色。
    factor: Rgba,
    /// 段の前の CURRENT を 0 から 1 で止めるか。
    bounded: bool,
}

impl Shaded {
    /// 頂点の色 `diffuse` の画素の色。
    ///
    /// # 契約
    /// - 後: [`Chain::color`] と同じ値 @test(the_plain_forms_give_the_colors_of_the_chain)
    pub(in crate::fixed3d) fn color(self, diffuse: Rgba) -> Rgba {
        self.stage.color(diffuse, self.factor, self.bounded)
    }
}

/// テクスチャの色の作り方。
#[derive(Clone, Copy, Debug)]
enum Form<'a> {
    /// [`Modulate`] の段。
    Stage {
        /// 段。
        stage: Modulate<'a>,
        /// 段の前の CURRENT を 0 から 1 で止めるか。
        bounded: bool,
    },
    /// 標本と頂点の色を掛けるだけの画素シェーダー ([`PixelProgram::product`])。
    Product,
}

/// テクスチャを一つ読む手順の、画素の色の作り方。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Modulated<'a> {
    /// 段の番号。
    index: usize,
    /// 段のテクスチャ。
    texture: &'a Texture<'a>,
    /// 色の作り方。
    form: Form<'a>,
    /// 標本の整数の和の、端数の扱い。
    sums: Sums,
}

impl<'a> Modulated<'a> {
    /// 段のテクスチャと番号。
    ///
    /// # 契約
    /// - 後: 手順の持つもの @test(the_plain_forms_give_the_colors_of_the_chain)
    pub(in crate::fixed3d) const fn texture(&self) -> (usize, &'a Texture<'a>) {
        (self.index, self.texture)
    }

    /// 標本の整数の和の、端数の扱い。
    ///
    /// # 契約
    /// - 後: 手順の持つ扱い @test(the_plain_forms_give_the_colors_of_the_chain)
    pub(in crate::fixed3d) const fn sums(&self) -> Sums {
        self.sums
    }

    /// 段のテクスチャの標本 `texel` と、頂点の色 `diffuse` の画素の色。
    ///
    /// # 契約
    /// - 後: [`Chain::color`] と同じ値 @test(the_plain_forms_give_the_colors_of_the_chain) @test(the_plain_forms_give_the_colors_of_the_program)
    pub(in crate::fixed3d) fn color(&self, texel: Rgba, diffuse: Rgba) -> Rgba {
        match self.form {
            Form::Stage { stage, bounded } => stage.modulated(texel, diffuse, bounded),
            Form::Product => {
                let ([red, green, blue, alpha], [r, g, b, a]) = (texel, diffuse);
                [(red * r).clamp(0.0, 1.0), (green * g).clamp(0.0, 1.0), (blue * b).clamp(0.0, 1.0), (alpha * a).clamp(0.0, 1.0)]
            }
        }
    }
}

impl<'a> Chain<'a> {
    /// 画素ごとの解読が要らない形。
    ///
    /// # 契約
    /// - 拒む: カラーキーのテクスチャがあるか、形のどれでもなければ `None`
    /// - 後: 形の色が [`Chain::color`] と同じ @test(the_plain_forms_give_the_colors_of_the_chain) @test(the_plain_forms_give_the_colors_of_the_program)
    pub(in crate::fixed3d) fn plain(&self) -> Option<Plain<'a>> {
        if self.kills() {
            return None;
        }
        if self.shader.is_some() {
            return self.program().map(Plain::Modulated);
        }
        let bounded = self.bounded_from == 0;
        if let Some(stage) = self.direct {
            return Some(Plain::Modulated(Modulated { index: stage.index, texture: stage.texture, form: Form::Stage { stage, bounded }, sums: self.sums }));
        }
        let stage = if self.steps.is_empty() { Unsampled::DIFFUSE } else { Unsampled::of(&self.steps)? };
        Some(Plain::Vertex(Shaded { stage, factor: self.factor, bounded }))
    }

    /// 画素シェーダーの手順の形。
    ///
    /// # 契約
    /// - 拒む: 標本と頂点の色を掛けるだけのプログラムでないか、テクスチャが無いか、成分によって標本の端数の扱いが違えば `None`
    /// - 後: 読む段の標本の形 @test(the_plain_forms_give_the_colors_of_the_program)
    fn program(&self) -> Option<Modulated<'a>> {
        let (program, _, stages) = self.shader.as_ref()?;
        let index = program.product()?;
        let stages: &'a [Stage<'a>; STAGES] = stages;
        let texture = stages.get(index)?.texture.as_ref()?;
        let [first, _] = &self.kept;
        let kept = first.get(index).copied()?;
        let sums = if kept == 0 {
            self.sums
        } else if kept == 0xF {
            Sums::Kept
        } else {
            return None;
        };
        Some(Modulated { index, texture, form: Form::Product, sums })
    }
}

#[cfg(test)]
mod tests;
