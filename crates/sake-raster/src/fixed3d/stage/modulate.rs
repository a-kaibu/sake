//! テクスチャの色に頂点の色を掛ける一段だけの手順。アルファはテクスチャか頂点の色か、その積。
//!
//! 段の並びがこの形のとき、画素ごとの段の置き場と演算の解読を通らずに色を作る。値は段を順に重ねる手順と同じ。

use super::*;

/// 頂点の色を読む引数。CURRENT は段の前に止まることがあり、頂点の色そのものは止まらない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vertexed {
    /// D3DTA_DIFFUSE。
    Diffuse,
    /// D3DTA_CURRENT。初めの段では頂点の色。
    Current,
}

impl Vertexed {
    /// 引数が頂点の色を読むなら、その読み方。
    ///
    /// # 契約
    /// - 拒む: 印の無い DIFFUSE でも CURRENT でもなければ `None`
    /// - 後: 引数の読む色 @test(a_modulate_stage_takes_the_direct_path_and_others_do_not)
    fn of(argument: Option<Argument>) -> Option<Self> {
        if argument == Some(Argument::plain(Source::Diffuse)) {
            Some(Vertexed::Diffuse)
        } else {
            (argument == Some(Argument::plain(Source::Current))).then_some(Vertexed::Current)
        }
    }

    /// 頂点の色 `diffuse` のうち、この引数の読む色。
    ///
    /// # 契約
    /// - 後: CURRENT を読み `bounded` なら 0 から 1 で止めた色、他は `diffuse` @test(the_direct_color_is_what_the_stage_combines)
    fn read(self, diffuse: Rgba, bounded: bool) -> Rgba {
        if self == Vertexed::Current && bounded {
            let [red, green, blue, alpha] = diffuse;
            [red.clamp(0.0, 1.0), green.clamp(0.0, 1.0), blue.clamp(0.0, 1.0), alpha.clamp(0.0, 1.0)]
        } else {
            diffuse
        }
    }
}

/// 段のアルファの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Alpha {
    /// SELECTARG1 のテクスチャ。
    Texel,
    /// SELECTARG1 の頂点の色。
    Vertex(Vertexed),
    /// MODULATE の (テクスチャ, 頂点の色)。
    Product(Vertexed),
}

/// その形に解けた段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Modulate<'a> {
    /// 段の番号。
    pub(super) index: usize,
    /// 段のテクスチャ。
    pub(super) texture: &'a Texture<'a>,
    /// 色に掛ける頂点の色。
    color: Vertexed,
    /// アルファ。
    alpha: Alpha,
}

impl<'a> Modulate<'a> {
    /// 手順 `steps` がその形の一段だけなら、その段。
    ///
    /// # 契約
    /// - 拒む: 段が一つでないか、前の凹凸の段が座標を動かすか、テクスチャが無いか、次の段の標本を掛けるか、色の演算が MODULATE の
    ///   (テクスチャ, 頂点の色か CURRENT) でないか、アルファの演算が SELECTARG1 のテクスチャか頂点の色、MODULATE の (テクスチャ, 頂点の色)
    ///   のどれでもなければ `None`
    /// - 後: 段の番号とテクスチャ @test(a_modulate_stage_takes_the_direct_path_and_others_do_not)
    pub(super) fn of(steps: &[Step<'a>]) -> Option<Self> {
        let [step] = steps else { return None };
        let stage: &'a Stage<'a> = step.stage;
        let Work::Combine { opacity: Opacity::Combined, ahead: None } = step.work else { return None };
        let [_, left, right] = stage.color.arguments;
        let [_, own, other] = stage.alpha.arguments;
        let texel = Some(Argument::plain(Source::Texture));
        let plain = step.moved.is_none() && stage.color.operation == Operation::Product(Gain::One) && left == texel;
        let color = Vertexed::of(right).filter(|_| plain)?;
        let selects = stage.alpha.operation == (Operation::First { ahead: false });
        let alpha = if selects && own == texel {
            Alpha::Texel
        } else if selects {
            Alpha::Vertex(Vertexed::of(own)?)
        } else if stage.alpha.operation == Operation::Product(Gain::One) && own == texel {
            Alpha::Product(Vertexed::of(other)?)
        } else {
            return None;
        };
        stage.texture.as_ref().map(|texture| Modulate { index: step.index, texture, color, alpha })
    }

    /// 値 `input` の画素の色。`bounded` なら、段の前の CURRENT を 0 から 1 で止める (D3D8.STAGE.CLAMP)。
    ///
    /// # 契約
    /// - 後: 段のテクスチャの標本と頂点の色の [`Self::modulated`] @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn color<V: Varied>(self, input: &V, bounded: bool, sums: Sums) -> Rgba {
        self.modulated(read(self.texture, input, self.index, sums), input.diffuse(), bounded)
    }

    /// 標本 `texel` と頂点の色 `diffuse` の、段の答え。
    ///
    /// # 契約
    /// - 後: その形の段の [`Step::combined`] と同じ値 @test(the_direct_color_is_what_the_stage_combines)
    pub(super) fn modulated(self, [red, green, blue, alpha]: Rgba, diffuse: Rgba, bounded: bool) -> Rgba {
        let [r, g, b, _] = self.color.read(diffuse, bounded);
        let alpha = match self.alpha {
            Alpha::Texel => alpha,
            Alpha::Vertex(from) => {
                let [_, _, _, own] = from.read(diffuse, bounded);
                own
            }
            Alpha::Product(from) => {
                let [_, _, _, own] = from.read(diffuse, bounded);
                alpha * own
            }
        };
        [red * r, green * g, blue * b, alpha]
    }
}

#[cfg(test)]
pub(super) mod tests;
