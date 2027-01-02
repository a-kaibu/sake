//! 画素ごとの解読が要らない段の並び。三角形の前に一度解いて、画素の繰り返しを形ごとに分ける。

use super::*;

/// 画素ごとに変わらない形に解けた段の並び。どれも画素を捨てず、奥行を書かない。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) enum Plain<'a> {
    /// 働く段が無く、頂点の色がそのまま画素の色。
    Diffuse,
    /// テクスチャの色に頂点の色を掛ける一段 ([`Modulate`])。
    Modulated(Modulated<'a>),
}

/// [`Modulate`] の段の、画素の色の作り方。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Modulated<'a> {
    /// 段。
    stage: Modulate<'a>,
    /// 段の前の CURRENT を 0 から 1 で止めるか。
    bounded: bool,
    /// 標本の整数の和の、端数の扱い。
    sums: Sums,
}

impl<'a> Modulated<'a> {
    /// 段のテクスチャと番号。
    ///
    /// # 契約
    /// - 後: 段の持つもの @test(the_plain_forms_give_the_colors_of_the_chain)
    pub(in crate::fixed3d) const fn texture(&self) -> (usize, &'a Texture<'a>) {
        (self.stage.index, self.stage.texture)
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
    /// - 後: [`Chain::color`] と同じ値 @test(the_plain_forms_give_the_colors_of_the_chain)
    pub(in crate::fixed3d) fn color(&self, texel: Rgba, diffuse: Rgba) -> Rgba {
        self.stage.modulated(texel, diffuse, self.bounded)
    }
}

impl<'a> Chain<'a> {
    /// 画素ごとの解読が要らない形。
    ///
    /// # 契約
    /// - 拒む: シェーダーか、カラーキーのテクスチャがあるか、二つの形のどちらでもなければ `None`
    /// - 後: 形の色が [`Chain::color`] と同じ @test(the_plain_forms_give_the_colors_of_the_chain)
    pub(in crate::fixed3d) fn plain(&self) -> Option<Plain<'a>> {
        if self.shader.is_some() || self.kills() {
            return None;
        }
        match self.direct {
            Some(stage) => Some(Plain::Modulated(Modulated { stage, bounded: self.bounded_from == 0, sums: self.sums })),
            None => self.steps.is_empty().then_some(Plain::Diffuse),
        }
    }
}

#[cfg(test)]
mod tests;
