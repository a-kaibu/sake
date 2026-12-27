//! テクスチャの段 (D3DTEXTURESTAGESTATETYPE の演算と引数) の色。
//!
//! 節: D3D9.STAGE.OP (単精度の式で、段ごとに 0 から 1 で止める)、D3D9.STAGE.NOTEX (テクスチャの無い段の引数は、色が 1 でアルファが CURRENT のもの)、
//! D3D9.STAGE.DISABLE・MULTI (COLOROP が DISABLE の段で終わる)、D3D9.STAGE.ALPHADISABLE、D3D9.STAGE.PASTOP、D3D9.STAGE.BUMP (凹凸の段の次の段の座標を
//! 動かす)、D3D9.STAGE.BUMPCHAIN (続く段のある凹凸の段は何も書かず、前にテクスチャの足りない段があればその段から先が消える)。

mod live;

use super::draw::Generation;
use sake_num::{Absent, OrAbsent as _};

use super::program::{CONSTANTS, Inputs, PixelProgram, Place, SAMPLERS, Shade};
use super::aniso::Footprint;
use super::color::Rgba;
use super::format::Format;
use super::texgen::Coordinates;
use super::texture::{Sums, Texture};
use crate::single::narrow;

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
    /// 前の段が D3DTSS_RESULTARG で置いた、計算の途中の値。
    Temp,
}

/// 段の答えの置き場 (D3DTSS_RESULTARG)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    /// CURRENT。
    Current,
    /// TEMP。
    Temp,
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
    const fn of(word: u32) -> Option<Self> {
        let source = match word & !0x30 {
            0 => Source::Diffuse,
            1 => Source::Current,
            2 => Source::Texture,
            3 => Source::Factor,
            4 => Source::Specular,
            5 => Source::Temp,
            _ => return None,
        };
        Some(Argument { source, replicate: word & 0x20 != 0, complement: word & 0x10 != 0 })
    }

    /// 色 `source` を、印を付けずに読む引数。
    ///
    /// # 契約
    /// - 後: 二つの印のどちらも無い引数 @test(sake::guests d3d8rules::the_default_host_matches_windows)
    const fn plain(source: Source) -> Self {
        Argument { source, replicate: false, complement: false }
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
    fn uses(&self, source: Source) -> bool {
        self.arguments.iter().flatten().any(|argument| argument.source == source)
    }

    /// テクスチャを読むか。
    ///
    /// # 契約
    /// - 後: 引数か、演算の割合がテクスチャなら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn uses_texture(&self) -> bool {
        self.operation.mixes_texture() || self.uses(Source::Texture)
    }
}

/// 一つの段。
#[derive(Clone, Debug)]
pub struct Stage<'a> {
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
    /// 答えの置き場。
    into: Destination,
}

/// 段の演算の番号と引数の語: 演算、零番目・一つ目・二つ目の引数。
pub type Words = (u32, [u32; 3]);

impl<'a> Stage<'a> {
    /// 画素シェーダーの読む段: テクスチャと座標だけを持つ。
    ///
    /// # 契約
    /// - 後: 演算の無い段にテクスチャと座標を持たせたもの @test(sake::guests d3d8ps::the_default_host_matches_windows)
    #[must_use]
    pub fn sampled(mut self, texture: Option<Texture<'a>>, coordinates: Coordinates, (bump, luminance): ([f32; 4], [f32; 2])) -> Self {
        self.bump = bump;
        self.luminance = luminance;
        self.texture = texture;
        self.coordinates = coordinates;
        self
    }

    /// 色とアルファの演算の語 `color`・`alpha` と、テクスチャの段。
    ///
    /// # 契約
    /// - 拒む: 演算の読む引数が、測っていない色や印なら `None`
    /// - 後: 演算を解いた段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub fn new(color: Words, alpha: Words, texture: Option<Texture<'a>>, coordinates: Coordinates, (bump, luminance): ([f32; 4], [f32; 2])) -> Option<Self> {
        Some(Stage { color: Combine::of(color.0, color.1)?, alpha: Combine::of(alpha.0, alpha.1)?, texture, coordinates, bump, luminance, into: Destination::Current })
    }

    /// 答えを D3DTSS_RESULTARG の値 `register` の置き場に置く段。
    ///
    /// # 契約
    /// - 拒む: CURRENT (1) と TEMP (5) でないか、TEMP に置く段の演算が PREMODULATE か凹凸か列挙に無い番号なら `None` (画素を測っていない)
    /// - 後: 置き場を持つ段 @test(sake::guests d3d8temp::the_default_host_matches_windows)
    #[must_use]
    pub fn writing(mut self, register: u32) -> Option<Self> {
        self.into = match register {
            1 => Destination::Current,
            5 if !self.premodulates() && !matches!(self.color.operation, Operation::Bump { .. } | Operation::Unlisted { .. }) && !matches!(self.alpha.operation, Operation::Unlisted { .. }) => Destination::Temp,
            _ => return None,
        };
        Some(self)
    }

    /// 次の段のテクスチャを掛けるか (PREMODULATE)。
    ///
    /// # 契約
    /// - 後: 色かアルファの演算が PREMODULATE なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn premodulates(&self) -> bool {
        let ahead = Operation::First { ahead: true };
        self.color.operation == ahead || self.alpha.operation == ahead
    }

    /// 段を使うか。
    ///
    /// # 契約
    /// - 後: 色の演算が DISABLE でなければ真。テクスチャの無い段は、色の演算がテクスチャの引数を読むなら使わない (凹凸の演算は読まない) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn is_on(&self) -> bool {
        let operation = self.color.operation;
        let reads = self.color.uses(Source::Texture) && !matches!(operation, Operation::Bump { .. });
        operation != Operation::Disable && (self.texture.is_some() || !reads)
    }

    /// 演算がテクスチャを読むか。
    ///
    /// # 契約
    /// - 後: 色かアルファの演算が読めば真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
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
    fn depth(&self) -> f32;

    /// カメラからの隔たり (同次の座標)。
    ///
    /// # 契約
    /// - 後: 補間した逆数の逆数 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn distance(&self) -> f32;

    /// 頂点の色。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn diffuse(&self) -> Rgba;

    /// 頂点の反射の色。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn specular(&self) -> Rgba;

    /// 霧の掛からない割合。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn fog(&self) -> f32;

    /// 段 `stage` のテクスチャの座標。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn coordinates(&self, stage: usize) -> [f64; 2];

    /// 段 `stage` の座標の三つ目の成分。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8psdep::the_default_host_matches_windows)
    fn third(&self, stage: usize) -> f32;

    /// 段 `stage` の座標の四つ目の成分。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8ps14::the_default_host_matches_windows)
    fn fourth(&self, stage: usize) -> f32;

    /// 段 `stage` のテクスチャの座標の足跡。
    ///
    /// # 契約
    /// - 後: 右と下の画素への座標の変化 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn footprint(&self, stage: usize) -> Footprint;

    /// 段 `stage` の立方体の向きの、足跡を量る三つの画素 (元・右・下) の値。
    ///
    /// # 契約
    /// - 後: 画素の向き @test(sake::guests d3d8cube::the_default_host_matches_windows)
    fn around(&self, stage: usize) -> [[f32; 3]; 3];
}

/// 段 `stage` の立方体の向き。
fn toward<V: Varied>(input: &V, stage: usize) -> [f32; 3] {
    let [u, v] = input.coordinates(stage).map(narrow);
    [u, v, input.third(stage)]
}

/// 段 `stage` のテクスチャ `texture` の、画素の座標の標本。
fn read<V: Varied>(texture: &Texture<'_>, input: &V, stage: usize, sums: Sums) -> Rgba {
    if texture.around.is_some() {
        texture.sample_toward(toward(input, stage), || input.around(stage), sums)
    } else {
        texture.sample(input.coordinates(stage), || input.footprint(stage), sums)
    }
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
    /// 段の答えが、次の段に読まれる前に 0 から 1 で止まるか (D3D8.STAGE.CLAMP)。
    bounded: bool,
    /// 初めの段の CURRENT も 0 から 1 で止めるか。
    first_bounded: bool,
    /// D3DRS_TEXTUREFACTOR の色。
    factor: Rgba,
    /// 画素シェーダーと、その定数と、段。
    shader: Option<(&'a PixelProgram, &'a [Rgba; CONSTANTS], &'a [Stage<'a>; STAGES])>,
    /// 画素シェーダーの、phase と段ごとの刻みで持つ成分。
    kept: [[u8; SAMPLERS]; 2],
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
    /// TEMP の値。どの段も置く前は 0。
    temp: Rgba,
    /// 段の標本。
    texel: Option<Rgba>,
    /// D3DRS_TEXTUREFACTOR。
    factor: Rgba,
}

impl<'a> Chain<'a> {
    /// 段の並び `stages` の手順。`factor` は D3DRS_TEXTUREFACTOR の色、`shines` は頂点が反射の色を持つか、`added` は反射の色を足すか。
    ///
    /// # 契約
    /// - 後: 初めの DISABLE の前までの段。続く段のある凹凸の段の前にテクスチャの足りない段があれば、その段の前まで @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn new(stages: &'a [Stage<'a>; STAGES], factor: Rgba, shines: bool, added: bool) -> Self {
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
        Chain { steps, sums, shines, bounded: !(shines && added), first_bounded: true, factor, shader: None, kept: [[0; SAMPLERS]; 2] }
    }

    /// 世代 `generation` の手順。
    ///
    /// # 契約
    /// - 後: 初めの段の CURRENT を止めるのは Direct3D 8 だけ @test(sake::guests d3d7haltri::the_default_host_matches_windows)
    pub(super) const fn of(mut self, generation: Generation) -> Self {
        self.first_bounded = matches!(generation, Generation::Eight);
        self
    }

    /// 段の並び `stages` のテクスチャと座標で、画素シェーダー `program` を定数 `constants` で計算する手順。
    ///
    /// # 契約
    /// - 後: 段の演算を持たない手順 @test(sake::guests d3d8ps::the_default_host_matches_windows)
    pub(super) fn shaded(stages: &'a [Stage<'a>; STAGES], program: &'a PixelProgram, constants: &'a [Rgba; CONSTANTS]) -> Self {
        Chain { steps: Vec::new(), sums: Sums::Kept, shines: true, bounded: true, first_bounded: true, factor: [0.0; 4], shader: Some((program, constants, stages)), kept: program.kept() }
    }

    /// 描く先の形式 `format` に書く手順。
    ///
    /// # 契約
    /// - 後: 画素シェーダーの手順は、1 画素が 4 バイトの先なら、選んで写す段の和を切り捨てる @test(sake::guests d3d8psdep::the_default_host_matches_windows)
    pub(super) const fn onto(mut self, format: Format) -> Self {
        if self.shader.is_some() && format.bytes() == 4 {
            self.sums = Sums::Floored;
        }
        self
    }

    /// 画素を捨てることがあるか。
    ///
    /// # 契約
    /// - 後: texkill を持つシェーダーなら真 @test(sake::guests d3d8psco::the_default_host_matches_windows)
    pub(super) fn kills(&self) -> bool {
        self.shader.is_some_and(|(program, ..)| program.kills())
    }

    /// 画素の奥行を書くことがあるか。
    ///
    /// # 契約
    /// - 後: texdepth か texm3x2depth を持つシェーダーなら真 @test(sake::guests d3d8psz::the_default_host_matches_windows)
    pub(super) fn deepens(&self) -> bool {
        self.shader.is_some_and(|(program, ..)| program.deepens())
    }

    /// 値 `input` の画素の色と、シェーダーの書いた奥行。texkill の捨てる画素は `None`。
    ///
    /// # 契約
    /// - 後: 最後に働いた段の CURRENT。働く段が無ければ頂点の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn color<V: Varied>(&self, input: &V) -> Option<Shade> {
        let diffuse = input.diffuse();
        if let Some((program, constants, stages)) = self.shader {
            return program.run([diffuse, input.specular()], constants, &Pixel { input, stages, sums: self.sums, kept: self.kept });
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
                    // Direct3D 7 の初めの段の CURRENT は頂点の色そのもので、補間で 1 をわずかに超えた分も演算に入る (d3d7haltri.golden の tex-mirror の (8, 0))。
                    if self.bounded && (at != 0 || self.first_bounded) {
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

impl Stage<'_> {
    /// `index` 番目の段の、アルファの作り方。
    ///
    /// # 契約
    /// - 後: 演算があれば演算。DISABLE なら CURRENT のアルファのままで、初めの段だけは色の演算が頂点の色か CURRENT を読まなければ 1 @test(sake::guests d3d8scene::the_default_host_matches_windows)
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

    /// 答え `made` に、次の段の標本 `next` を掛けた色。
    ///
    /// # 契約
    /// - 後: PREMODULATE の演算の段だけに掛けた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn premodulated(&self, [red, green, blue, alpha]: Rgba, [r, g, b, a]: Rgba) -> Rgba {
        let ahead = |combine: &Combine| combine.operation == Operation::First { ahead: true };
        let [red, green, blue] = if ahead(&self.color) { [red * r, green * g, blue * b] } else { [r, g, b] };
        [red, green, blue, if ahead(&self.alpha) { alpha * a } else { a }]
    }
}

/// 画素シェーダーの読む、一画素の段の値。
struct Pixel<'a, V> {
    input: &'a V,
    stages: &'a [Stage<'a>; STAGES],
    sums: Sums,
    /// phase と段ごとの、刻みで持つ成分。
    kept: [[u8; SAMPLERS]; 2],
}

impl<V: Varied> Inputs for Pixel<'_, V> {
    fn coordinates(&self, stage: usize) -> [f32; 3] {
        let [u, v] = self.input.coordinates(stage).map(narrow);
        [u, v, self.input.third(stage)]
    }

    fn raw(&self, set: usize) -> [f32; 4] {
        let [u, v, w] = self.coordinates(set);
        [u, v, w, self.input.fourth(set)]
    }

    fn sample(&self, phase: usize, stage: usize, place: Place) -> Rgba {
        let [u, v] = self.input.coordinates(stage);
        let at = match place {
            Place::Own => [u, v],
            Place::Moved([du, dv]) => [u + du, v + dv],
            Place::At(at) => at,
        };
        let texture = self.stages.get(stage).and_then(|stage| stage.texture.as_ref());
        // テクスチャの無い段の標本。
        let kept = self.kept.get(phase).and_then(|phase| phase.get(stage)).copied().absent_default(Absent::PastEnd);
        texture
            .map(|texture| {
                let sample = |sums| texture.sample(at, || self.input.footprint(stage), sums);
                match kept {
                    0 => sample(self.sums),
                    0xF => sample(Sums::Kept),
                    _ => {
                        let mut merged = sample(self.sums);
                        for (lane, (slot, fine)) in merged.iter_mut().zip(sample(Sums::Kept)).enumerate() {
                            if kept >> lane & 1 != 0 {
                                *slot = fine;
                            }
                        }
                        merged
                    }
                }
            })
            .absent(Absent::Windows("d3d8ps"), [1.0; 4])
    }

    fn bump(&self, stage: usize) -> ([f32; 4], [f32; 2]) {
        self.stages.get(stage).map(|stage| (stage.bump, stage.luminance)).absent_default(Absent::PastEnd)
    }
}

impl Step<'_> {
    /// 段のテクスチャの標本。`before` は前の段の標本。
    ///
    /// # 契約
    /// - 拒む: テクスチャが無ければ `None`
    /// - 後: 前が凹凸の段なら、`before` の赤と緑で動かした座標の標本に明るさを掛けた色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn sample<V: Varied>(&self, input: &V, before: Rgba, sums: Sums) -> Option<Rgba> {
        let texture = self.stage.texture.as_ref()?;
        let [u, v] = input.coordinates(self.index);
        let footprint = || input.footprint(self.index);
        let Some(bump) = self.moved else {
            return Some(read(texture, input, self.index, sums));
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
    fn combined(&self, registers: &Registers, opacity: Opacity) -> Rgba {
        let color = &self.stage.color;
        let [zero, one, two] = color.arguments.map(|argument| registers.read(argument, Part::Color));
        if color.operation == Operation::Dot {
            let ([ar, ag, ab, _], [br, bg, bb, _]) = (one, two);
            let part = |a: f32, b: f32| (a - 0.5) * (b - 0.5);
            return [((part(ar, br) + part(ag, bg) + part(ab, bb)) * 4.0).clamp(0.0, 1.0); 4];
        }
        let first = self.index == 0;
        let [_, left, right] = color.arguments;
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
                let arguments = alpha.arguments.map(|argument| {
                    let [_, _, _, alpha] = registers.read(argument, Part::Alpha);
                    alpha
                });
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

impl Registers {
    /// 引数 `argument` の色。読まない引数は 0。
    ///
    /// # 契約
    /// - 後: 選んだ色の、アルファを広げてから 1 から引いた値。無いテクスチャは色が 1 でアルファが CURRENT のもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn read(&self, argument: Option<Argument>, part: Part) -> Rgba {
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
    fn share(&self, share: Share) -> f32 {
        let [_, _, _, alpha] = match share {
            Share::Diffuse => self.diffuse,
            Share::Texture => self.texel.absent_default(Absent::Omitted),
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
    fn value(self, [zero, one, two]: [f32; 3], registers: &Registers) -> Option<f32> {
        let mix = |share: f32| two + share * (one - two);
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

#[cfg(test)]
mod proptests {
    use proptest::prelude::*;

    use super::{Coordinates, Operation, Stage};
    use crate::fixed3d::CoordinateCodes;

    proptest! {
        #[test]
        fn only_current_and_temp_hold_a_result(register in any::<u32>(), color in 1_u32..27, alpha in 1_u32..27) {
            let coordinates = Coordinates::of(CoordinateCodes { index: 0, flags: 0 }, [0.0; 16]);
            let made = coordinates.and_then(|coordinates| Stage::new((color, [1; 3]), (alpha, [1; 3]), None, coordinates, ([0.0; 4], [0.0; 2])));
            prop_assert!(made.is_some());
            let refused = matches!(Operation::of(color), Operation::First { ahead: true } | Operation::Bump { .. }) || Operation::of(alpha) == (Operation::First { ahead: true });
            let held = made.and_then(|stage| stage.writing(register)).is_some();
            prop_assert_eq!(held, register == 1 || register == 5 && !refused);
        }
    }
}
