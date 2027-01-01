//! 段の並びの一段の仕事: 標本と、演算の結果。

use super::*;

/// 段のアルファの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Opacity {
    /// アルファの演算。
    Combined,
    /// CURRENT のアルファのまま。
    Kept,
    /// 1。
    Full,
}

/// 段の働き。
#[derive(Clone, Copy, Debug)]
pub(super) enum Work<'a> {
    /// 演算の答えを CURRENT に書く。`ahead` は PREMODULATE の掛ける、次の段の番号とテクスチャ。
    Combine {
        /// アルファの作り方。
        opacity: Opacity,
        /// 次の段の番号とテクスチャ。
        ahead: Option<(usize, &'a Texture<'a>)>,
    },
    /// 凹凸の段: 次の段の座標を動かすだけ。
    Move,
    /// 最後の凹凸の段: 前の段の標本 (無ければ 0) を CURRENT に書く。
    Repeat,
}

/// 一つの画素で働く段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Step<'a> {
    /// 段の番号。
    pub(super) index: usize,
    /// 段。
    pub(super) stage: &'a Stage<'a>,
    /// 座標を動かす、前の凹凸の段。
    pub(super) moved: Option<&'a Stage<'a>>,
    /// 標本を取るか (読む物が無ければ取らない)。
    pub(super) sampled: bool,
    /// 働き。
    pub(super) work: Work<'a>,
}

impl Stage<'_> {
    /// `index` 番目の段の、アルファの作り方。
    ///
    /// # 契約
    /// - 後: 演算があれば演算。DISABLE なら CURRENT のアルファのままで、初めの段だけは色の演算が頂点の色か CURRENT を読まなければ 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn opacity(&self, index: usize) -> Opacity {
        let color = &self.color;
        let reads = matches!(color.operation, Operation::Mix(Share::Diffuse | Share::Current)) || color.uses(Source::Diffuse) || color.uses(Source::Current);
        if !matches!(self.alpha.operation, Operation::Disable | Operation::Dot) {
            Opacity::Combined
        } else if index > 0 || reads {
            Opacity::Kept
        } else {
            Opacity::Full
        }
    }

    /// 答え `made` に、次の段の標本 `next` を掛けた色。
    ///
    /// # 契約
    /// - 後: PREMODULATE の演算の段だけに掛けた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn premodulated(&self, [red, green, blue, alpha]: Rgba, [r, g, b, a]: Rgba) -> Rgba {
        let ahead = |combine: &Combine| combine.operation == Operation::First { ahead: true };
        let [red, green, blue] = if ahead(&self.color) { [red * r, green * g, blue * b] } else { [r, g, b] };
        [red, green, blue, if ahead(&self.alpha) { alpha * a } else { a }]
    }
}

impl Step<'_> {
    /// 段のテクスチャの標本。`before` は前の段の標本。
    ///
    /// # 契約
    /// - 拒む: テクスチャが無ければ `None`
    /// - 後: 前が凹凸の段なら、`before` の赤と緑で動かした座標の標本に明るさを掛けた色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    /// - 後: 立方体と体積のテクスチャは、三つ目の座標を動かさずに読む @test(sake::guests d3d8bumpcube::the_default_host_matches_windows)
    pub(super) fn sample<V: Varied>(&self, input: &V, before: Rgba, sums: Sums) -> Option<Rgba> {
        let texture = self.stage.texture.as_ref()?;
        let Some(bump) = self.moved else {
            return Some(read(texture, input, self.index, sums));
        };
        let [du, dv, light, _] = before.map(f64::from);
        let [m00, m01, m10, m11] = bump.bump.map(f64::from);
        let bright = bump.color.operation == (Operation::Bump { bright: true });
        let place = Place::Moved([m00 * du + m10 * dv, m01 * du + m11 * dv]);
        // 明るさを掛ける標本は、8 ビットへ切り捨てずに 1/128 の刻みで持つ。
        let [red, green, blue, alpha] = placed(texture, input, (self.index, place), if bright { Sums::Kept } else { sums });
        if !bright {
            return Some([red, green, blue, alpha]);
        }
        let [scale, offset] = bump.luminance.map(f64::from);
        let light = narrow((light * scale + offset).clamp(0.0, 1.0));
        let [red, green, blue] = [red, green, blue].map(|value| (value * light * 255.0).round_ties_even() / 255.0);
        Some([red, green, blue, alpha])
    }

    /// 演算の答えの色。
    ///
    /// # 契約
    /// - 後: 色とアルファの演算の、0 から 1 で止めた値。DOTPRODUCT3 はアルファにも同じ値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn combined(&self, registers: &Registers, opacity: Opacity) -> Rgba {
        let color = &self.stage.color;
        // 配列の `map` は wasm で展開されず画素ごとの呼び出しが残るので、引数は一つずつ読む。
        let [third, left, right] = color.arguments;
        let read = |argument| registers.read(argument, Part::Color);
        let (zero, one, two) = (read(third), read(left), read(right));
        if color.operation == Operation::Dot {
            let ([ar, ag, ab, _], [br, bg, bb, _]) = (one, two);
            let part = |a: f32, b: f32| (a - 0.5) * (b - 0.5);
            return [((part(ar, br) + part(ag, bg) + part(ab, bb)) * 4.0).clamp(0.0, 1.0); 4];
        }
        let first = self.index == 0;
        // 無い反射の色のアルファは 1 だが、二つ目の引数が D3DRS_TEXTUREFACTOR の色なら 0 (D3D8.STAGE.BARE)。
        let is_bare = !registers.shines && left == Some(Argument::plain(Source::Specular)) && right == Some(Argument::plain(Source::Factor));
        let ([zr, zg, zb, _], [or, og, ob, oa], [tr, tg, tb, _]) = (zero, one, two);
        let [cr, cg, cb, ca] = registers.current;
        let of = |arguments: [f32; 3], current: f32| {
            let special = || if let Operation::Pair(pair) = color.operation {
                pair.value(arguments, if is_bare { 0.0 } else { oa })
            } else if first {
                0.0
            } else {
                current
            };
            color.operation.value(arguments, registers).absent_with(Absent::Declined, special)
        };
        let (red, green, blue) = (of([zr, or, tr], cr), of([zg, og, tg], cg), of([zb, ob, tb], cb));
        let alpha = match opacity {
            Opacity::Kept => ca,
            Opacity::Full => 1.0,
            Opacity::Combined => {
                let alpha = &self.stage.alpha;
                let [_, _, _, own] = registers.diffuse;
                let read = |argument| {
                    let [_, _, _, alpha] = registers.read(argument, Part::Alpha);
                    alpha
                };
                let [third, second, last] = alpha.arguments;
                let arguments = [read(third), read(second), read(last)];
                let special = match (first, matches!(alpha.operation, Operation::Unlisted { opaque: false })) {
                    (false, _) => ca,
                    (true, true) => own,
                    (true, false) => 1.0,
                };
                alpha.operation.value(arguments, registers).absent(Absent::Declined, special)
            }
        };
        [red, green, blue, alpha]
    }
}
