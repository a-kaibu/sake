//! テクスチャの色を選ぶか頂点の色を掛ける一段だけの手順と、頂点の色か定数の色を選ぶだけの一段の手順。アルファはテクスチャか頂点の色か、その積。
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

/// 段の色の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Color {
    /// SELECTARG1 のテクスチャ。
    Texel,
    /// MODULATE の (テクスチャ, 頂点の色)。
    Product(Vertexed),
}

/// テクスチャを読まない段の選ぶ色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picked {
    /// 頂点の色。
    Vertex(Vertexed),
    /// D3DTA_TFACTOR。
    Factor,
}

impl Picked {
    /// 引数がその色を読むなら、その読み方。
    ///
    /// # 契約
    /// - 拒む: 印の無い DIFFUSE・CURRENT・TFACTOR のどれでもなければ `None`
    /// - 後: 引数の読む色 @test(a_stage_selecting_a_plain_color_needs_no_decoding)
    fn of(argument: Option<Argument>) -> Option<Self> {
        if argument == Some(Argument::plain(Source::Factor)) {
            Some(Picked::Factor)
        } else {
            Vertexed::of(argument).map(Picked::Vertex)
        }
    }

    /// 頂点の色 `diffuse` と定数の色 `factor` のうち、選ぶ色。
    ///
    /// # 契約
    /// - 後: 定数は `factor`、他は [`Vertexed::read`] @test(the_plain_forms_give_the_colors_of_the_chain)
    fn read(self, diffuse: Rgba, factor: Rgba, bounded: bool) -> Rgba {
        match self {
            Picked::Vertex(from) => from.read(diffuse, bounded),
            Picked::Factor => factor,
        }
    }
}

/// 色もアルファも頂点の色か定数の色を選ぶ、テクスチャを読まない段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Unsampled {
    /// 色の読み方。
    color: Picked,
    /// アルファの読み方。
    alpha: Picked,
}

impl Unsampled {
    /// 段の無い手順の作り方: 頂点の色そのもの。
    pub(super) const DIFFUSE: Self = Unsampled { color: Picked::Vertex(Vertexed::Diffuse), alpha: Picked::Vertex(Vertexed::Diffuse) };

    /// 手順 `steps` がその形の一段だけなら、その段。
    ///
    /// # 契約
    /// - 拒む: 段が一つでないか、前の凹凸の段が座標を動かすか、次の段の標本を掛けるか、色とアルファの演算のどちらかが SELECTARG1 の
    ///   頂点の色・CURRENT・定数の色でなければ `None`
    /// - 後: 色とアルファの読み方 @test(a_stage_selecting_a_plain_color_needs_no_decoding)
    pub(super) fn of(steps: &[Step<'_>]) -> Option<Self> {
        let [step] = steps else { return None };
        let Work::Combine { opacity: Opacity::Combined, ahead: None } = step.work else { return None };
        let selected = |combine: Combine| {
            let [_, own, _] = combine.arguments;
            Picked::of(own).filter(|_| combine.operation == (Operation::First { ahead: false }))
        };
        let (color, alpha) = (selected(step.stage.color)?, selected(step.stage.alpha)?);
        step.moved.is_none().then_some(Unsampled { color, alpha })
    }

    /// 頂点の色 `diffuse` と定数の色 `factor` の、段の答え。`bounded` なら、段の前の CURRENT を 0 から 1 で止める。
    ///
    /// # 契約
    /// - 後: その形の段の [`Step::combined`] と同じ値 @test(the_plain_forms_give_the_colors_of_the_chain)
    pub(super) fn color(self, diffuse: Rgba, factor: Rgba, bounded: bool) -> Rgba {
        let [red, green, blue, _] = self.color.read(diffuse, factor, bounded);
        let [_, _, _, alpha] = self.alpha.read(diffuse, factor, bounded);
        [red, green, blue, alpha]
    }
}

/// その形に解けた段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Modulate<'a> {
    /// 段の番号。
    pub(super) index: usize,
    /// 段のテクスチャ。
    pub(super) texture: &'a Texture<'a>,
    /// 色。
    color: Color,
    /// アルファ。
    alpha: Alpha,
}

impl<'a> Modulate<'a> {
    /// 手順 `steps` がその形の一段だけなら、その段。
    ///
    /// # 契約
    /// - 拒む: 段が一つでないか、前の凹凸の段が座標を動かすか、テクスチャが無いか、次の段の標本を掛けるか、色の演算が SELECTARG1 の
    ///   テクスチャでも MODULATE の (テクスチャ, 頂点の色か CURRENT) でもないか、アルファの演算が SELECTARG1 のテクスチャか頂点の色、MODULATE の (テクスチャ, 頂点の色)
    ///   のどれでもなければ `None`
    /// - 後: 段の番号とテクスチャ @test(a_modulate_stage_takes_the_direct_path_and_others_do_not)
    pub(super) fn of(steps: &[Step<'a>]) -> Option<Self> {
        let [step] = steps else { return None };
        let stage: &'a Stage<'a> = step.stage;
        let Work::Combine { opacity: Opacity::Combined, ahead: None } = step.work else { return None };
        let [_, left, right] = stage.color.arguments;
        let [_, own, other] = stage.alpha.arguments;
        let texel = Some(Argument::plain(Source::Texture));
        if step.moved.is_some() || left != texel {
            return None;
        }
        let color = if stage.color.operation == (Operation::First { ahead: false }) {
            Color::Texel
        } else if stage.color.operation == Operation::Product(Gain::One) {
            Color::Product(Vertexed::of(right)?)
        } else {
            return None;
        };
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
        let [red, green, blue] = match self.color {
            Color::Texel => [red, green, blue],
            Color::Product(from) => {
                let [r, g, b, _] = from.read(diffuse, bounded);
                [red * r, green * g, blue * b]
            }
        };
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
        [red, green, blue, alpha]
    }
}

#[cfg(test)]
pub(super) mod tests;
