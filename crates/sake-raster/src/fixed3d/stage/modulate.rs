//! テクスチャの色に頂点の色を掛け、アルファはテクスチャのものにする一段だけの手順。
//!
//! 段の並びがこの形のとき、画素ごとの段の置き場と演算の解読を通らずに色を作る。値は段を順に重ねる手順と同じ。

use super::*;

/// その形に解けた段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Modulate<'a> {
    /// 段の番号。
    index: usize,
    /// 段のテクスチャ。
    texture: &'a Texture<'a>,
    /// 掛ける色が CURRENT か。CURRENT は段の前に止まることがあり、頂点の色そのものは止まらない。
    current: bool,
}

impl<'a> Modulate<'a> {
    /// 手順 `steps` がその形の一段だけなら、その段。
    ///
    /// # 契約
    /// - 拒む: 段が一つでないか、前の凹凸の段が座標を動かすか、テクスチャが無いか、次の段の標本を掛けるか、色の演算が MODULATE の
    ///   (テクスチャ, 頂点の色か CURRENT) でないか、アルファの演算が SELECTARG1 のテクスチャでなければ `None`
    /// - 後: 段の番号とテクスチャ @test(a_modulate_stage_takes_the_direct_path_and_others_do_not)
    pub(super) fn of(steps: &[Step<'a>]) -> Option<Self> {
        let [step] = steps else { return None };
        let stage: &'a Stage<'a> = step.stage;
        let Work::Combine { opacity: Opacity::Combined, ahead: None } = step.work else { return None };
        let [_, left, right] = stage.color.arguments;
        let [_, own, _] = stage.alpha.arguments;
        let texel = Some(Argument::plain(Source::Texture));
        // 初めの段の CURRENT は頂点の色。
        let current = right == Some(Argument::plain(Source::Current));
        let vertex = current || right == Some(Argument::plain(Source::Diffuse));
        let plain = step.moved.is_none()
            && stage.color.operation == Operation::Product(Gain::One)
            && left == texel
            && vertex
            && stage.alpha.operation == (Operation::First { ahead: false })
            && own == texel;
        stage.texture.as_ref().filter(|_| plain).map(|texture| Modulate { index: step.index, texture, current })
    }

    /// 値 `input` の画素の色。`bounded` なら、段の前の CURRENT を 0 から 1 で止める (D3D8.STAGE.CLAMP)。
    ///
    /// # 契約
    /// - 後: 段のテクスチャの標本と頂点の色の [`modulated`] @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn color<V: Varied>(self, input: &V, bounded: bool, sums: Sums) -> Rgba {
        modulated(read(self.texture, input, self.index, sums), self.vertex(input.diffuse(), bounded))
    }

    /// 頂点の色 `diffuse` のうち、掛ける色。
    ///
    /// # 契約
    /// - 後: CURRENT を読み `bounded` なら 0 から 1 で止めた色、他は `diffuse` @test(the_direct_color_is_what_the_stage_combines)
    fn vertex(self, diffuse: Rgba, bounded: bool) -> Rgba {
        if self.current && bounded { diffuse.map(|value| value.clamp(0.0, 1.0)) } else { diffuse }
    }
}

/// 標本 `texel` の色に `vertex` の色を掛け、アルファは標本のもの。
///
/// # 契約
/// - 後: MODULATE と SELECTARG1 の段の [`Step::combined`] と同じ値 @test(the_direct_color_is_what_the_stage_combines)
pub(super) fn modulated([red, green, blue, alpha]: Rgba, [r, g, b, _]: Rgba) -> Rgba {
    [red * r, green * g, blue * b, alpha]
}

#[cfg(test)]
mod tests;
