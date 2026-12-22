//! テクスチャの段 (D3DTEXTURESTAGESTATETYPE の演算と引数) の色。
//!
//! 節: D3D9.STAGE.OP (単精度の式で、段ごとに 0 から 1 で止める)、D3D9.STAGE.NOTEX (テクスチャの無い段の引数は、色が 1 でアルファが CURRENT のもの)、
//! D3D9.STAGE.DISABLE・MULTI (COLOROP が DISABLE の段で終わる)、D3D9.STAGE.ALPHADISABLE、D3D9.STAGE.PASTOP、D3D9.STAGE.BUMP (凹凸の段の次の段の座標を
//! 動かす)、D3D9.STAGE.BUMPCHAIN (続く段のある凹凸の段は何も書かず、前にテクスチャの足りない段があればその段から先が消える)。

use super::aniso::Footprint;
use super::color::Rgba;
use super::texgen::Coordinates;
use super::texture::{Sums, Texture};
use crate::win::single::narrow;

/// テクスチャの段の数。
pub(super) const STAGES: usize = 8;

/// 演算 (D3DTEXTUREOP)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    /// 段を使わない。
    Disable,
    /// 一つ目の引数。`ahead` なら次の段のテクスチャを掛ける (PREMODULATE)。
    First {
        /// PREMODULATE か。
        ahead: bool,
    },
    /// 二つ目の引数。
    Second,
    /// 積の (2 の冪の) 倍。
    Product(Gain),
    /// 和。
    Sum,
    /// 和から半分を引いた値の倍。
    SignedSum(Gain),
    /// 差。
    Difference,
    /// 和から積を引いた値。
    SmoothSum,
    /// アルファの割合の混ぜ。
    Mix(Share),
    /// 掛けてあるテクスチャの、アルファの割合の混ぜ。
    MixPremultiplied,
    /// 色だけの演算: アルファと色を組にする。
    Pair(Pair),
    /// 凹凸。`bright` なら明るさも読む。
    Bump {
        /// BUMPENVMAPLUMINANCE か。
        bright: bool,
    },
    /// 色の内積を全ての段へ。
    Dot,
    /// 零番目の引数と、積の和。
    MultiplyAdd,
    /// 零番目の引数の割合の混ぜ。
    Lerp,
    /// 列挙に無い番号。
    Unlisted {
        /// 初めの段のアルファが 1 になる番号 (32) か。
        opaque: bool,
    },
}

/// 演算の倍率。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gain {
    /// 1 倍。
    One,
    /// 2 倍。
    Two,
    /// 4 倍。
    Four,
}

/// 混ぜる割合のアルファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Share {
    /// 頂点の色。
    Diffuse,
    /// テクスチャ。
    Texture,
    /// D3DRS_TEXTUREFACTOR。
    Factor,
    /// CURRENT。
    Current,
}

/// 段の答えの、引数を使う部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// 赤・緑・青。
    Color,
    /// アルファ。
    Alpha,
}

/// アルファと色の組の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pair {
    /// MODULATEALPHA_ADDCOLOR。
    AlphaAddColor,
    /// MODULATECOLOR_ADDALPHA。
    ColorAddAlpha,
    /// MODULATEINVALPHA_ADDCOLOR。
    InverseAlphaAddColor,
    /// MODULATEINVCOLOR_ADDALPHA。
    InverseColorAddAlpha,
}

impl Operation {
    /// 番号 `code` の演算。
    ///
    /// # 契約
    /// - 後: 番号の演算 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (列挙に無い番号も実機の値がある)
    #[flux_rs::spec(fn(u32) -> Self)]
    const fn of(code: u32) -> Self {
        match code {
            1 => Operation::Disable,
            2 => Operation::First { ahead: false },
            3 => Operation::Second,
            4 => Operation::Product(Gain::One),
            5 => Operation::Product(Gain::Two),
            6 => Operation::Product(Gain::Four),
            7 => Operation::Sum,
            8 => Operation::SignedSum(Gain::One),
            9 => Operation::SignedSum(Gain::Two),
            10 => Operation::Difference,
            11 => Operation::SmoothSum,
            12 => Operation::Mix(Share::Diffuse),
            13 => Operation::Mix(Share::Texture),
            14 => Operation::Mix(Share::Factor),
            15 => Operation::MixPremultiplied,
            16 => Operation::Mix(Share::Current),
            17 => Operation::First { ahead: true },
            18 => Operation::Pair(Pair::AlphaAddColor),
            19 => Operation::Pair(Pair::ColorAddAlpha),
            20 => Operation::Pair(Pair::InverseAlphaAddColor),
            21 => Operation::Pair(Pair::InverseColorAddAlpha),
            22 => Operation::Bump { bright: false },
            23 => Operation::Bump { bright: true },
            24 => Operation::Dot,
            25 => Operation::MultiplyAdd,
            26 => Operation::Lerp,
            other => Operation::Unlisted { opaque: other == 32 },
        }
    }

    /// 零番目・一つ目・二つ目の引数を読むか。
    ///
    /// # 契約
    /// - 後: 演算の式に出る引数が真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> [bool; _])]
    const fn reads(self) -> [bool; 3] {
        match self {
            Operation::First { .. } => [false, true, false],
            Operation::Second => [false, false, true],
            Operation::MultiplyAdd | Operation::Lerp => [true, true, true],
            Operation::Disable | Operation::Product(_) | Operation::Sum | Operation::SignedSum(_) | Operation::Difference | Operation::SmoothSum | Operation::Mix(_) | Operation::MixPremultiplied | Operation::Pair(_) | Operation::Bump { .. } | Operation::Dot | Operation::Unlisted { .. } => [false, true, true],
        }
    }

    /// 引数に依らず、テクスチャのアルファを読むか。
    ///
    /// # 契約
    /// - 後: BLENDTEXTUREALPHA と BLENDTEXTUREALPHAPM なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn mixes_texture(self) -> bool {
        matches!(self, Operation::Mix(Share::Texture) | Operation::MixPremultiplied)
    }
}

/// 引数の読む色 (D3DTA_SELECTMASK)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    /// 頂点の色。
    Diffuse,
    /// 前の段の答え。
    Current,
    /// 段のテクスチャ。
    Texture,
    /// D3DRS_TEXTUREFACTOR。
    Factor,
    /// 頂点の反射の色。
    Specular,
}

/// 演算の引数 (D3DTA)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Argument {
    /// 読む色。
    source: Source,
    /// アルファを四つに広げるか。
    replicate: bool,
    /// 1 から引くか。
    complement: bool,
}

impl Argument {
    /// 語 `word` の引数。
    ///
    /// # 契約
    /// - 拒む: 測っていない色や印なら `None`
    /// - 後: 読む色と二つの印 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    const fn of(word: u32) -> Option<Self> {
        let source = match word & !0x30 {
            0 => Source::Diffuse,
            1 => Source::Current,
            2 => Source::Texture,
            3 => Source::Factor,
            4 => Source::Specular,
            _ => return None,
        };
        Some(Argument { source, replicate: word & 0x20 != 0, complement: word & 0x10 != 0 })
    }
}

/// 色かアルファの一つの演算と、読む引数。
#[derive(Clone, Copy, Debug)]
struct Combine {
    /// 演算。
    operation: Operation,
    /// 零番目・一つ目・二つ目の引数。読まなければ `None`。
    arguments: [Option<Argument>; 3],
}

impl Combine {
    /// 番号 `operation` と引数の語 `arguments` (零番目・一つ目・二つ目)。
    ///
    /// # 契約
    /// - 拒む: 演算の読む引数が [`Argument::of`] の拒むものなら `None`
    /// - 後: 読む引数だけを持つ演算 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32, [u32; _]) -> Option<Self>)]
    fn of(operation: u32, arguments: [u32; 3]) -> Option<Self> {
        let operation = Operation::of(operation);
        let mut read = [None; 3];
        if operation != Operation::Disable {
            for ((made, word), used) in read.iter_mut().zip(arguments).zip(operation.reads()) {
                if used {
                    *made = Some(Argument::of(word)?);
                }
            }
        }
        Some(Combine { operation, arguments: read })
    }

    /// 引数のどれかが `source` を読むか。
    ///
    /// # 契約
    /// - 後: 演算の読む引数の中にあれば真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Source) -> bool)]
    fn uses(&self, source: Source) -> bool {
        self.arguments.iter().flatten().any(|argument| argument.source == source)
    }

    /// テクスチャを読むか。
    ///
    /// # 契約
    /// - 後: 引数か、演算の割合がテクスチャなら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn uses_texture(&self) -> bool {
        self.operation.mixes_texture() || self.uses(Source::Texture)
    }
}

/// 一つの段。
#[derive(Clone, Copy, Debug)]
pub(in crate::win) struct Stage<'a> {
    /// 色の演算。
    color: Combine,
    /// アルファの演算。
    alpha: Combine,
    /// テクスチャ。
    texture: Option<Texture<'a>>,
    /// 座標の作り方。
    pub(super) coordinates: Coordinates,
    /// 次の段の座標を動かす行列 (D3DTSS_BUMPENVMAT00・01・10・11)。
    bump: [f32; 4],
    /// 明るさに掛ける値と足す値 (D3DTSS_BUMPENVLSCALE・BUMPENVLOFFSET)。
    luminance: [f32; 2],
}

/// 段の演算の番号と引数の語: 演算、零番目・一つ目・二つ目の引数。
pub(in crate::win) type Words = (u32, [u32; 3]);

impl<'a> Stage<'a> {
    /// 色とアルファの演算の語 `color`・`alpha` と、テクスチャの段。
    ///
    /// # 契約
    /// - 拒む: 演算の読む引数が、測っていない色や印なら `None`
    /// - 後: 演算を解いた段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(Words, Words, Option<Texture>, Coordinates, ([f32; _], [f32; _])) -> Option<Self>)]
    pub(in crate::win) fn new(color: Words, alpha: Words, texture: Option<Texture<'a>>, coordinates: Coordinates, (bump, luminance): ([f32; 4], [f32; 2])) -> Option<Self> {
        Some(Stage { color: Combine::of(color.0, color.1)?, alpha: Combine::of(alpha.0, alpha.1)?, texture, coordinates, bump, luminance })
    }

    /// 次の段のテクスチャを掛けるか (PREMODULATE)。
    ///
    /// # 契約
    /// - 後: 色かアルファの演算が PREMODULATE なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn premodulates(&self) -> bool {
        let ahead = Operation::First { ahead: true };
        self.color.operation == ahead || self.alpha.operation == ahead
    }

    /// 段を使うか。
    ///
    /// # 契約
    /// - 後: 色の演算が DISABLE でなければ真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn is_on(&self) -> bool {
        self.color.operation != Operation::Disable && (self.texture.is_some() || !self.color.uses(Source::Texture))
    }

    /// 演算がテクスチャを読むか。
    ///
    /// # 契約
    /// - 後: 色かアルファの演算が読めば真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn uses_texture(&self) -> bool {
        self.color.uses_texture() || self.alpha.uses(Source::Texture) || self.alpha.operation == Operation::Mix(Share::Texture)
    }
}

/// 段のアルファの作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opacity {
    /// アルファの演算。
    Combined,
    /// CURRENT のアルファのまま。
    Kept,
    /// 1。
    Full,
}

/// 段の働き。
#[derive(Clone, Copy, Debug)]
enum Work<'a> {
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
struct Step<'a> {
    /// 段の番号。
    index: usize,
    /// 段。
    stage: &'a Stage<'a>,
    /// 座標を動かす、前の凹凸の段。
    moved: Option<&'a Stage<'a>>,
    /// 標本を取るか (読む物が無ければ取らない)。
    sampled: bool,
    /// 働き。
    work: Work<'a>,
}

/// 画素の値の元: 頂点の値を画素へ補間したもの。
pub(super) trait Varied {
    /// 奥行。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> f32)]
    fn depth(&self) -> f32;

    /// カメラからの隔たり (同次の座標)。
    ///
    /// # 契約
    /// - 後: 補間した逆数の逆数 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> f32)]
    fn distance(&self) -> f32;

    /// 頂点の色。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn diffuse(&self) -> Rgba;

    /// 頂点の反射の色。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> [f32; _])]
    fn specular(&self) -> Rgba;

    /// 段 `stage` のテクスチャの座標。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, usize) -> [f64; _])]
    fn coordinates(&self, stage: usize) -> [f64; 2];

    /// 段 `stage` のテクスチャの座標の足跡。
    ///
    /// # 契約
    /// - 後: 右と下の画素への座標の変化 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 段の番号はどの値でも
    #[flux_rs::spec(fn(&Self, usize) -> Footprint)]
    fn footprint(&self, stage: usize) -> Footprint;
}

/// 段の並びを、画素ごとに変わらない手順に解いたもの。
#[derive(Clone, Debug)]
pub(super) struct Chain<'a> {
    /// 働く段。
    steps: Vec<Step<'a>>,
    /// 標本の整数の和の、端数の扱い。
    sums: Sums,
    /// 頂点が反射の色を持つか。
    shines: bool,
    /// D3DRS_TEXTUREFACTOR の色。
    factor: Rgba,
}

/// 一つの画素の、演算の読む色。
#[derive(Clone, Copy, Debug)]
struct Registers {
    /// 頂点の色。
    diffuse: Rgba,
    /// 頂点の反射の色。無ければ 0。
    specular: Rgba,
    /// 頂点が反射の色を持つか。
    shines: bool,
    /// 前の段の答え。
    current: Rgba,
    /// 段の標本。
    texel: Option<Rgba>,
    /// D3DRS_TEXTUREFACTOR。
    factor: Rgba,
}

impl<'a> Chain<'a> {
    /// 段の並び `stages` の手順。`factor` は D3DRS_TEXTUREFACTOR の色。
    ///
    /// # 契約
    /// - 後: 初めの DISABLE の前までの段。続く段のある凹凸の段の前にテクスチャの足りない段があれば、その段の前まで @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&[Stage; _], [f32; _], bool) -> Self)]
    pub(super) fn new(stages: &'a [Stage<'a>; STAGES], factor: Rgba, shines: bool) -> Self {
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
            steps.push(Step { index, stage, moved, sampled: stage.uses_texture() || matches!(work, Work::Move) || index.checked_sub(1).and_then(|i| stages.get(i)).is_some_and(|s| s.premodulates()), work });
            moved = bump.then_some(stage);
            // 次の段のテクスチャを掛ける段の次にテクスチャが無ければ、次の段からは使わない。
            if stage.premodulates() && next.is_some_and(|next| next.texture.is_none()) {
                break;
            }
        }
        let picks = |combine: &Combine| matches!(combine.operation, Operation::First { ahead: false } | Operation::Second);
        let sums = if steps.iter().all(|step| picks(&step.stage.color) && picks(&step.stage.alpha)) { Sums::Floored } else { Sums::Kept };
        Chain { steps, sums, shines, factor }
    }

    /// 値 `input` の画素の色。
    ///
    /// # 契約
    /// - 後: 最後に働いた段の CURRENT。働く段が無ければ頂点の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &V) -> [f32; _])]
    pub(super) fn color<V: Varied>(&self, input: &V) -> Rgba {
        let diffuse = input.diffuse();
        let mut registers = Registers { diffuse, specular: input.specular(), shines: self.shines, current: diffuse, texel: None, factor: self.factor };
        let mut settled: Option<&Stage<'_>> = None;
        for step in &self.steps {
            let before = registers.texel;
            if step.sampled {
                registers.texel = step.sample(input, before.unwrap_or_default(), self.sums);
            }
            match step.work {
                Work::Combine { opacity, ahead } => {
                    registers.current = settled.map_or(registers.current, |stage| stage.settled(registers.current));
                    settled = Some(step.stage);
                    registers.current = step.combined(&registers, opacity);
                    if let Some((index, texture)) = ahead {
                        let next = texture.sample(input.coordinates(index), || input.footprint(index), self.sums);
                        registers.current = step.stage.premodulated(registers.current, next);
                    }
                }
                Work::Move => {}
                Work::Repeat => registers.current = before.unwrap_or_default(),
            }
        }
        registers.current
    }
}

impl Stage<'_> {
    /// `index` 番目の段の、アルファの作り方。
    ///
    /// # 契約
    /// - 後: 演算があれば演算。DISABLE なら CURRENT のアルファのままで、初めの段だけは色の演算が頂点の色か CURRENT を読まなければ 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (0 かどうかだけを見る)
    #[flux_rs::spec(fn(&Self, usize) -> Opacity)]
    fn opacity(&self, index: usize) -> Opacity {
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

    /// この段の答え `made` を、次の段が読む値。
    ///
    /// # 契約
    /// - 後: 0 から 1 で止めた値。アルファの演算が ADDSMOOTH なら色を、色の演算が引数を選ぶだけならアルファを、止めない (D3D8.STAGE.CLAMP) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _]) -> [f32; _])]
    fn settled(&self, made: Rgba) -> Rgba {
        let ([red, green, blue, alpha], [r, g, b, a]) = (made.map(|value| value.clamp(0.0, 1.0)), made);
        let [red, green, blue] = if self.alpha.operation == Operation::SmoothSum { [r, g, b] } else { [red, green, blue] };
        [red, green, blue, if matches!(self.color.operation, Operation::First { ahead: false } | Operation::Second) { a } else { alpha }]
    }

    /// 答え `made` に、次の段の標本 `next` を掛けた色。
    ///
    /// # 契約
    /// - 後: PREMODULATE の演算の段だけに掛けた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _], [f32; _]) -> [f32; _])]
    fn premodulated(&self, [red, green, blue, alpha]: Rgba, [r, g, b, a]: Rgba) -> Rgba {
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
    #[flux_rs::spec(fn(&Self, &V, [f32; _], Sums) -> Option<[f32; _]>)]
    fn sample<V: Varied>(&self, input: &V, before: Rgba, sums: Sums) -> Option<Rgba> {
        let texture = self.stage.texture.as_ref()?;
        let [u, v] = input.coordinates(self.index);
        let footprint = || input.footprint(self.index);
        let Some(bump) = self.moved else {
            return Some(texture.sample([u, v], footprint, sums));
        };
        let [du, dv, light, _] = before.map(f64::from);
        let [m00, m01, m10, m11] = bump.bump.map(f64::from);
        let [red, green, blue, alpha] = texture.sample([u + (m00 * du + m10 * dv), v + (m01 * du + m11 * dv)], footprint, sums);
        if bump.color.operation != (Operation::Bump { bright: true }) {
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
    #[flux_rs::spec(fn(&Self, &Registers, Opacity) -> [f32; _])]
    fn combined(&self, registers: &Registers, opacity: Opacity) -> Rgba {
        let color = &self.stage.color;
        let [zero, one, two] = color.arguments.map(|argument| registers.read(argument, Part::Color));
        if color.operation == Operation::Dot {
            let ([ar, ag, ab, _], [br, bg, bb, _]) = (one, two);
            let part = |a: f32, b: f32| (a - 0.5) * (b - 0.5);
            return [((part(ar, br) + part(ag, bg) + part(ab, bb)) * 4.0).clamp(0.0, 1.0); 4];
        }
        let first = self.index == 0;
        let ([zr, zg, zb, _], [or, og, ob, oa], [tr, tg, tb, _]) = (zero, one, two);
        let [cr, cg, cb, ca] = registers.current;
        let of = |arguments: [f32; 3], current: f32| {
            let special = || if let Operation::Pair(pair) = color.operation {
                let [_, one, _] = color.arguments;
                let [_, _, _, own] = registers.read(one, Part::Alpha);
                pair.value(arguments, if pair == Pair::AlphaAddColor { own } else { oa })
            } else if first {
                0.0
            } else {
                current
            };
            color.operation.value(arguments, registers).unwrap_or_else(special)
        };
        let (red, green, blue) = (of([zr, or, tr], cr), of([zg, og, tg], cg), of([zb, ob, tb], cb));
        let alpha = match opacity {
            Opacity::Kept => ca,
            Opacity::Full => 1.0,
            Opacity::Combined => {
                let alpha = &self.stage.alpha;
                let [_, _, _, own] = registers.diffuse;
                let arguments = alpha.arguments.map(|argument| {
                    let [_, _, _, alpha] = registers.read(argument, Part::Alpha);
                    alpha
                });
                let special = match (first, matches!(alpha.operation, Operation::Unlisted { opaque: false })) {
                    (false, _) => ca,
                    (true, true) => own,
                    (true, false) => 1.0,
                };
                alpha.operation.value(arguments, registers).unwrap_or(special)
            }
        };
        [red, green, blue, alpha]
    }
}

impl Registers {
    /// 引数 `argument` の色。読まない引数は 0。
    ///
    /// # 契約
    /// - 後: 選んだ色の、アルファを広げてから 1 から引いた値。無いテクスチャは色が 1 でアルファが CURRENT のもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Option<Argument>, Part) -> [f32; _])]
    fn read(&self, argument: Option<Argument>, part: Part) -> Rgba {
        let Some(Argument { source, replicate, complement }) = argument else { return [0.0; 4] };
        let mut color = match source {
            Source::Diffuse => self.diffuse,
            Source::Current => self.current,
            Source::Texture => self.texel.unwrap_or_default(),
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
    /// - 後: 選んだ色のアルファ。無いテクスチャは 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Share) -> f32)]
    fn share(&self, share: Share) -> f32 {
        let [_, _, _, alpha] = match share {
            Share::Diffuse => self.diffuse,
            Share::Texture => self.texel.unwrap_or_default(),
            Share::Factor => self.factor,
            Share::Current => self.current.map(|value| value.clamp(0.0, 1.0)),
        };
        alpha
    }
}

impl Pair {
    /// 引数 `one`・`two` と、一つ目の引数のアルファ `alpha` の値。
    ///
    /// # 契約
    /// - 後: 演算の式の単精度の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _], f32) -> f32)]
    fn value(self, [_, one, two]: [f32; 3], alpha: f32) -> f32 {
        match self {
            Pair::AlphaAddColor => one + alpha * two,
            Pair::ColorAddAlpha => one * two + alpha,
            Pair::InverseAlphaAddColor => (1.0 - alpha) * two + one,
            Pair::InverseColorAddAlpha => (1.0 - one) * two + alpha,
        }
    }
}

impl Gain {
    /// 倍率。
    ///
    /// # 契約
    /// - 後: 1・2・4 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> f32)]
    const fn factor(self) -> f32 {
        match self {
            Gain::One => 1.0,
            Gain::Two => 2.0,
            Gain::Four => 4.0,
        }
    }
}

impl Operation {
    /// 引数 (零番目・一つ目・二つ目) の値。
    ///
    /// # 契約
    /// - 拒む: 組・凹凸・内積・列挙に無い番号と、使わない段の演算なら `None`
    /// - 後: 演算の式の、止める前の単精度の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, [f32; _], &Registers) -> Option<f32>)]
    fn value(self, [zero, one, two]: [f32; 3], registers: &Registers) -> Option<f32> {
        let mix = |share: f32| one * share + two * (1.0 - share);
        Some(match self {
            Operation::First { .. } => one,
            Operation::Second => two,
            Operation::Product(gain) => one * two * gain.factor(),
            Operation::Sum => one + two,
            Operation::SignedSum(gain) => (one + two - 0.5) * gain.factor(),
            Operation::Difference => one - two,
            Operation::SmoothSum => one + two - one * two,
            Operation::Mix(share) => mix(registers.share(share)),
            Operation::MixPremultiplied => one + two * (1.0 - registers.share(Share::Texture)),
            Operation::MultiplyAdd => zero + one * two,
            Operation::Lerp => zero * one + (1.0 - zero) * two,
            Operation::Disable | Operation::Pair(_) | Operation::Bump { .. } | Operation::Dot | Operation::Unlisted { .. } => return None,
        })
    }
}
