//! 段を順に重ねて画素の色を作る。

use super::*;

/// 段の並びを、画素ごとに変わらない手順に解いたもの。
#[derive(Clone, Debug)]
pub(in crate::fixed3d) struct Chain<'a> {
    /// 働く段。
    pub(super) steps: Vec<Step<'a>>,
    /// 標本の整数の和の、端数の扱い。
    pub(super) sums: Sums,
    /// 頂点が反射の色を持つか。
    pub(super) shines: bool,
    /// 段の答えが、次の段に読まれる前に 0 から 1 で止まるか (D3D8.STAGE.CLAMP)。
    pub(in crate::fixed3d) bounded_from: usize,
    /// D3DRS_TEXTUREFACTOR の色。
    pub(super) factor: Rgba,
    /// 画素シェーダーと、その定数と、段。
    pub(super) shader: Option<(&'a PixelProgram, Held, &'a [Stage<'a>; STAGES])>,
    /// 画素シェーダーの、phase と段ごとの刻みで持つ成分。
    pub(super) kept: [[u8; SAMPLERS]; 2],
    /// 段の並びが [`Modulate`] の形なら、その段。
    pub(super) direct: Option<Modulate<'a>>,
}

/// 一つの画素の、演算の読む色。
#[derive(Clone, Copy, Debug)]
pub(super) struct Registers {
    /// 頂点の色。
    pub(super) diffuse: Rgba,
    /// 頂点の反射の色。無ければ 0。
    pub(super) specular: Rgba,
    /// 頂点が反射の色を持つか。
    pub(super) shines: bool,
    /// 前の段の答え。
    pub(super) current: Rgba,
    /// TEMP の値。どの段も置く前は 0。
    pub(super) temp: Rgba,
    /// 段の標本。
    pub(super) texel: Option<Rgba>,
    /// D3DRS_TEXTUREFACTOR。
    pub(super) factor: Rgba,
}

impl<'a> Chain<'a> {
    /// 段の並び `stages` の手順。`factor` は D3DRS_TEXTUREFACTOR の色、`shines` は頂点が反射の色を持つか、`added` は反射の色を足すか。
    ///
    /// # 契約
    /// - 後: 初めの DISABLE の前までの段。続く段のある凹凸の段の前にテクスチャの足りない段があれば、その段の前まで @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn new(stages: &'a [Stage<'a>; STAGES], factor: Rgba, shines: bool, added: bool) -> Self {
        let mut steps: Vec<Step<'a>> = Vec::new();
        let mut moved = None;
        for (index, stage) in stages.iter().enumerate() {
            if !stage.is_on() {
                break;
            }
            let next = stages.get(index.saturating_add(1)).filter(|next| next.is_on());
            let bump = matches!(stage.color.operation, Operation::Bump { .. });
            let work = match (bump, next) {
                (true, Some(_)) => Work::Move,
                (true, None) => {
                    // 前の段の標本が答えになる。
                    if let Some(before) = steps.last_mut() {
                        before.sampled = true;
                    }
                    Work::Repeat
                }
                (false, next) => {
                    let ahead = next.filter(|_| stage.premodulates()).and_then(|next| next.texture.as_ref()).map(|texture| (index.saturating_add(1), texture));
                    Work::Combine { opacity: stage.opacity(index), ahead }
                }
            };
            steps.push(Step { index, stage, moved, sampled: stage.uses_texture() || matches!(work, Work::Move) || index.checked_sub(1).and_then(|i| stages.get(i)).is_some_and(Stage::premodulates), work });
            moved = bump.then_some(stage);
            // 次の段のテクスチャを掛ける段の次にテクスチャが無ければ、次の段からは使わない。
            if stage.premodulates() && next.is_some_and(|next| next.texture.is_none()) {
                break;
            }
        }
        let sums = live::sums(&steps);
        let direct = Modulate::of(&steps);
        Chain { direct, steps, sums, shines, bounded_from: if shines && added { usize::MAX } else { 0 }, factor, shader: None, kept: [[0; SAMPLERS]; 2] }
    }

    /// 段の並び `stages` のテクスチャと座標で、画素シェーダー `program` を定数 `constants` で計算する手順。
    ///
    /// # 契約
    /// - 後: 段の演算を持たない手順 @test(sake::guests d3d8ps::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn shaded(stages: &'a [Stage<'a>; STAGES], program: &'a PixelProgram, constants: &'a [Rgba; CONSTANTS]) -> Self {
        Chain { direct: None, steps: Vec::new(), sums: Sums::Kept, shines: true, bounded_from: 0, factor: [0.0; 4], shader: Some((program, program.held(constants), stages)), kept: program.kept() }
    }

    /// 描く先の形式 `format` に書く手順。
    ///
    /// # 契約
    /// - 後: 画素シェーダーの手順は、1 画素が 4 バイトの先なら、選んで写す段の和を切り捨てる @test(sake::guests d3d8psdep::the_default_host_matches_windows)
    pub(in crate::fixed3d) const fn onto(mut self, format: Format) -> Self {
        if self.shader.is_some() && format.bytes() == 4 {
            self.sums = Sums::Floored;
        }
        self
    }

    /// 画素を捨てることがあるか。
    ///
    /// # 契約
    /// - 後: texkill を持つシェーダーか、透ける画素のあるテクスチャなら真 @test(sake::guests d3d8psco::the_default_host_matches_windows) @test(sake::guests d3d7halkey::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn kills(&self) -> bool {
        self.shader.as_ref().is_some_and(|(program, ..)| program.kills()) || self.keyed().is_some()
    }

    /// カラーキーを持つテクスチャを読む段の、番号とテクスチャ。
    fn keyed(&self) -> Option<(usize, &Texture<'a>)> {
        self.steps.iter().find_map(|step| step.stage.texture.as_ref().filter(|texture| texture.key.is_some()).map(|texture| (step.index, texture)))
    }

    /// 画素の奥行を書くことがあるか。
    ///
    /// # 契約
    /// - 後: texdepth か texm3x2depth を持つシェーダーなら真 @test(sake::guests d3d8psz::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn deepens(&self) -> bool {
        self.shader.as_ref().is_some_and(|(program, ..)| program.deepens())
    }

    /// 値 `input` の画素の色と、シェーダーの書いた奥行。texkill の捨てる画素は `None`。
    ///
    /// # 契約
    /// - 後: 最後に働いた段の CURRENT。働く段が無ければ頂点の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn color<V: Varied>(&self, input: &V) -> Option<Shade> {
        let diffuse = input.diffuse();
        if let Some((program, ref held, stages)) = self.shader {
            return program.run([diffuse, input.specular()], held, &Pixel { input, stages, sums: self.sums, kept: self.kept });
        }
        if self.keyed().is_some_and(|(stage, texture)| texture.hides(input.coordinates(stage))) {
            return None;
        }
        if let Some(direct) = self.direct {
            return Some(Shade { color: direct.color(input, self.bounded_from == 0, self.sums), depth: None });
        }
        let mut registers = Registers { diffuse, specular: input.specular(), shines: self.shines, current: diffuse, temp: [0.0; 4], texel: None, factor: self.factor };
        // 画素に出る答え。最後の段の答えは、置き場に依らず画素に出る。
        let mut result = diffuse;
        for (at, step) in self.steps.iter().enumerate() {
            let before = registers.texel;
            if step.sampled {
                registers.texel = step.sample(input, before.absent_default(Absent::Omitted), self.sums);
            }
            match step.work {
                Work::Combine { opacity, ahead } => {
                    if at >= self.bounded_from {
                        registers.current = registers.current.map(|value| value.clamp(0.0, 1.0));
                        registers.temp = registers.temp.map(|value| value.clamp(0.0, 1.0));
                    }
                    result = step.combined(&registers, opacity);
                    match step.stage.into {
                        Destination::Current => registers.current = result,
                        Destination::Temp => registers.temp = result,
                    }
                    if let Some((index, texture)) = ahead {
                        let next = read(texture, input, index, self.sums);
                        registers.current = step.stage.premodulated(registers.current, next);
                        result = registers.current;
                    }
                }
                Work::Move => {}
                Work::Repeat => {
                    registers.current = before.absent_default(Absent::Omitted);
                    result = registers.current;
                }
            }
        }
        Some(Shade { color: result, depth: None })
    }
}

impl Registers {
    /// 引数 `argument` の色。読まない引数は 0。
    ///
    /// # 契約
    /// - 後: 選んだ色の、アルファを広げてから 1 から引いた値。無いテクスチャは色が 1 でアルファが CURRENT のもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn read(&self, argument: Option<Argument>, part: Part) -> Rgba {
        let Some(Argument { source, replicate, complement }) = argument else { return [0.0; 4] };
        let mut color = match source {
            Source::Diffuse => self.diffuse,
            Source::Current => self.current,
            Source::Temp => self.temp,
            Source::Texture => self.texel.absent_default(Absent::Omitted),
            Source::Factor => self.factor,
            Source::Specular => match (self.shines, part) {
                (false, Part::Color) if complement && !replicate => [0.0; 4],
                (false, Part::Color) => [0.0, 0.0, 0.0, 1.0],
                (true, _) | (false, Part::Alpha) => self.specular,
            },
        };
        if replicate {
            let [_, _, _, alpha] = color;
            color = [alpha; 4];
        }
        if complement { color.map(|value| 1.0 - value) } else { color }
    }

    /// 混ぜる割合 `share` のアルファ。
    ///
    /// # 契約
    /// - 後: 選んだ色のアルファ。無いテクスチャは 0 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn share(&self, share: Share) -> f32 {
        let [_, _, _, alpha] = match share {
            Share::Diffuse => self.diffuse,
            Share::Texture => self.texel.absent_default(Absent::Omitted),
            Share::Factor => self.factor,
            Share::Current => self.current.map(|value| value.clamp(0.0, 1.0)),
        };
        alpha
    }
}
