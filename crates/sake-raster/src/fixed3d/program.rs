//! 画素シェーダー (ps_1_x) の実行する形。版の語の読み取りと受ける形の検査は装置の側が持ち、ここは解いた命令を一画素ずつ計算する。

use sake_num::{Absent, OrAbsent as _};

use super::color::Rgba;

mod kept;
#[cfg(test)]
mod tests;

/// テクスチャの段の数 (ps_1_4)。
pub const SAMPLERS: usize = 6;
/// 一時のレジスターの数 (ps_1_4)。
pub const TEMPS: usize = 6;
/// 定数のレジスターの数。
pub const CONSTANTS: usize = 8;

/// 読むレジスター。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Register {
    /// r#。
    Temp(usize),
    /// v# (0 は頂点の色、1 は反射の色)。
    Color(usize),
    /// c#。
    Constant(usize),
    /// t# (ps_1_1 から ps_1_3)。
    Texture(usize),
}

impl Register {
    /// 書けるレジスターの値を、r# の並び `temps` か t# の並び `textures` から引く。
    ///
    /// # 契約
    /// - 後: r# か t# の番号の所。v# と c# と範囲の外は無い @test(sake_raster::fixed3d::program::tests::only_temporaries_and_textures_have_a_slot)
    pub fn slot<'a, T>(self, temps: &'a mut [T], textures: &'a mut [T]) -> Option<&'a mut T> {
        match self {
            Register::Temp(index) => temps.get_mut(index),
            Register::Texture(index) => textures.get_mut(index),
            Register::Color(_) | Register::Constant(_) => None,
        }
    }
}

/// 読んだ値に掛ける修飾。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    /// そのまま。
    Plain,
    /// -x。
    Negate,
    /// x - 0.5。
    Bias,
    /// 0.5 - x。
    NegateBias,
    /// 2x - 1。
    Signed,
    /// 1 - 2x。
    NegateSigned,
    /// 1 - x。
    Complement,
    /// 2x。
    Twice,
    /// -2x。
    NegateTwice,
}

impl Modifier {
    fn apply(self, value: f32) -> f32 {
        match self {
            Modifier::Plain => value,
            Modifier::Negate => -value,
            Modifier::Bias => value - 0.5,
            Modifier::NegateBias => 0.5 - value,
            Modifier::Signed => 2.0 * value - 1.0,
            Modifier::NegateSigned => 1.0 - 2.0 * value,
            Modifier::Complement => 1.0 - value,
            Modifier::Twice => 2.0 * value,
            Modifier::NegateTwice => -2.0 * value,
        }
    }
}

/// 読む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operand {
    /// レジスター。
    pub register: Register,
    /// 全ての成分に広げる一つの成分。
    pub replicate: Option<usize>,
    /// 修飾。
    pub modifier: Modifier,
}

/// 演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    /// a。
    Move(Operand),
    /// a + b。
    Add(Operand, Operand),
    /// a - b。
    Subtract(Operand, Operand),
    /// a b + c。
    MultiplyAdd(Operand, Operand, Operand),
    /// a b。
    Multiply(Operand, Operand),
    /// 三成分の内積。
    Dot3(Operand, Operand),
    /// 四成分の内積。
    Dot4(Operand, Operand),
    /// a b + (1 - a) c。
    Interpolate(Operand, Operand, Operand),
    /// a > 0.5 なら b、他は c。
    Above(Operand, Operand, Operand),
    /// a >= 0 なら b、他は c。
    Positive(Operand, Operand, Operand),
    /// bem: a の赤と緑に、書く r# の番号の段の凹凸の行列を掛けた b の赤と緑を足す。
    Bump(Operand, Operand),
}

/// 答えに掛ける倍率。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// x1。
    One,
    /// _x2。
    Twice,
    /// _x4。
    Four,
    /// _x8。
    Eight,
    /// _d2。
    Half,
    /// _d4。
    Quarter,
    /// _d8。
    Eighth,
}

impl Scale {
    const fn factor(self) -> f32 {
        match self {
            Scale::One => 1.0,
            Scale::Twice => 2.0,
            Scale::Four => 4.0,
            Scale::Eight => 8.0,
            Scale::Half => 0.5,
            Scale::Quarter => 0.25,
            Scale::Eighth => 0.125,
        }
    }
}

/// 一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    /// 演算。
    pub operation: Operation,
    /// 書く r# か t#。
    pub to: Register,
    /// 書く成分 (下の桁から赤、緑、青、アルファ)。
    pub mask: u8,
    /// _sat。
    pub saturate: bool,
    /// 倍率。
    pub scale: Scale,
}

/// 同じ枠で実行する命令。どちらも書く前の値を読む。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Issue {
    /// 一つ目。
    pub first: Step,
    /// 並べて実行する二つ目。
    pub second: Option<Step>,
}

/// ps_1_4 の texld と texcrd の座標の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexOrigin {
    /// t# (番号の組の座標)。
    Set(usize),
    /// r# (段の前で書いた値)。
    Temp(usize),
}

/// ps_1_4 の texld と texcrd の座標の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TexSource {
    /// 元。
    pub from: TexOrigin,
    /// 三つ目の成分に四つ目を読むか (.xyw)。
    pub fourth: bool,
    /// 横と縦を三つ目の成分で割るか (_dz と _dw)。
    pub divide: bool,
}

/// テクスチャの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetch {
    /// tex・texld: 段の番号のテクスチャを、段の座標で読む。
    Sample {
        /// 書くレジスター。
        to: Register,
        /// 段と座標の番号。
        stage: usize,
    },
    /// texcoord: 段の座標を 0 から 1 で止め、アルファを 1 にする。
    Coordinate {
        /// 書くレジスター。
        to: Register,
        /// 座標の番号。
        stage: usize,
    },
    /// ps_1_4 の texld: 段の番号のテクスチャを、引数の座標で読む。
    Load {
        /// 書く r#。
        to: Register,
        /// 段の番号。
        stage: usize,
        /// 座標の引数。
        source: TexSource,
    },
    /// texcrd: 引数の座標を置く。割るなら赤と緑、他は赤緑青。
    Copy {
        /// 書く r#。
        to: Register,
        /// 座標の引数。
        source: TexSource,
    },
    /// 先に読んだレジスターの値で、次を読むか計算する命令。
    Dependent {
        /// 書くレジスター。
        to: Register,
        /// 段と座標の番号。
        stage: usize,
        /// 読む前の値。
        source: Operand,
        /// 値の使い方。
        lookup: Lookup,
    },
    /// texkill: 段の座標に負の成分があれば画素を捨てる。
    Kill {
        /// 座標の番号。
        stage: usize,
    },
    /// ps_1_4 の texkill の r#: 赤緑青に負の成分があれば画素を捨てる。
    KillTemp(usize),
    /// texm3x2depth: 前の段と段の座標と `source` の内積の比を画素の奥行にする。
    DepthRows {
        /// 段と座標の番号。
        stage: usize,
        /// 読む前の値。
        source: Operand,
    },
    /// ps_1_4 の texdepth: r# の赤を緑で割った値を画素の奥行にする。
    DepthRatio(usize),
}

/// 画素シェーダーの答え。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shade {
    /// 色。
    pub color: Rgba,
    /// シェーダーの書いた奥行。書かなければ、補間した奥行を使う。
    pub depth: Option<f32>,
}

/// 奥行の比 `over / under`。割る値が 0 なら 1。
fn ratio(over: f32, under: f32) -> f32 {
    if under == 0.0 { 1.0 } else { over / under }
}

/// 読んだ値 s と段の座標の使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// texbem と texbeml: 段の座標を、段の凹凸の行列を掛けた s の赤と緑だけ動かして読む。
    Bump {
        /// 読んだ色に、三つ目の座標から作る明るさを掛けるか (texbeml)。
        lit: bool,
    },
    /// texreg2ar: (s.a, s.r) で読む。
    AlphaRed,
    /// texreg2gb: (s.g, s.b) で読む。
    GreenBlue,
    /// texreg2rgb: (s.r, s.g) で読む。
    RedGreen,
    /// texdp3tex: (座標と s の内積, 0) で読む。
    DotAlong,
    /// texdp3: 座標と s の内積の色。
    Dot,
    /// texm3x2tex: 前の段と段の座標と s の内積で読む。
    Rows2,
    /// texm3x3tex: 二つ前の段からの座標と s の内積で読む。
    Rows3,
    /// texm3x3: 三つの内積の色。
    Product,
    /// texm3x3spec: 三つの内積を法線にして、定数の視線を映した向きで読む。
    Mirrored(usize),
    /// texm3x3vspec: 三つの内積を法線にして、視線を映した向きで読む。
    Viewed,
}

/// 画素の位置の、段の読み方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    /// 段の座標。
    Own,
    /// 段の座標を動かした所。
    Moved([f64; 2]),
    /// 決めた座標。
    At([f64; 2]),
}

/// 一画素の読む段の値。
pub(super) trait Inputs {
    /// 段の座標の三成分。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8psco::the_default_host_matches_windows)
    fn coordinates(&self, stage: usize) -> [f32; 3];

    /// 番号 `set` の組の座標の四成分 (割る値の旗のない段の横と縦と三つ目と四つ目)。
    ///
    /// # 契約
    /// - 後: 画素の中心の値 @test(sake::guests d3d8ps14::the_default_host_matches_windows)
    fn raw(&self, set: usize) -> [f32; 4];

    /// 段のテクスチャの、`place` の色。
    ///
    /// # 契約
    /// - 後: 段の標本の状態で読んだ色 @test(sake::guests d3d8ps::the_default_host_matches_windows)
    ///
    /// `phase` は ps_1_4 の phase の後なら 1。
    fn sample(&self, phase: usize, stage: usize, place: Place) -> Rgba;

    /// 段の凹凸の行列と、明るさの倍率とずれ。
    ///
    /// # 契約
    /// - 後: 段の状態の値 @test(sake::guests d3d8psdep::the_default_host_matches_windows)
    fn bump(&self, stage: usize) -> ([f32; 4], [f32; 2]);
}

/// 法線 `n` で視線 `e` を映した向き `2 (n・e) n - (n・n) e` の、前の二成分で読んだ色。長さは法線の長さの二乗だけ伸びる。
fn mirrored([nx, ny, nz]: [f32; 3], [ex, ey, ez]: [f32; 3], at: impl Fn(f32, f32) -> Rgba) -> Rgba {
    let (along, length) = (2.0 * (nx * ex + ny * ey + nz * ez), nx * nx + ny * ny + nz * nz);
    at(along * nx - length * ex, along * ny - length * ey)
}

/// 解いた画素シェーダー。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PixelProgram {
    /// テクスチャの命令。
    pub fetches: Vec<Fetch>,
    /// def の定数。
    pub defined: Vec<(usize, Rgba)>,
    /// 演算。
    pub steps: Vec<Issue>,
    /// ps_1_4 の phase の後の命令。phase が無ければ空。
    pub later: Phase,
}

/// phase の後の段の命令。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Phase {
    /// テクスチャの命令。
    pub fetches: Vec<Fetch>,
    /// 演算。
    pub steps: Vec<Issue>,
}

/// 一画素の計算のレジスター。
struct Machine<'a> {
    temps: [Rgba; TEMPS],
    textures: [Rgba; SAMPLERS],
    colors: [Rgba; 2],
    constants: &'a [Rgba; CONSTANTS],
    /// 書いた奥行。
    depth: Option<f32>,
}

impl Machine<'_> {
    /// 引数の値。無い番号は 0。
    fn read(&self, operand: Operand) -> Rgba {
        let held = match operand.register {
            Register::Temp(index) => self.temps.get(index),
            Register::Color(index) => self.colors.get(index),
            Register::Constant(index) => self.constants.get(index),
            Register::Texture(index) => self.textures.get(index),
        };
        let value = held.copied().absent_default(Absent::PastEnd);
        let value = match operand.replicate {
            Some(part) => [value.get(part).copied().absent(Absent::PastEnd, 0.0); 4],
            None => value,
        };
        value.map(|part| operand.modifier.apply(part))
    }

    fn evaluate(&self, operation: Operation, bump: [f32; 4]) -> Rgba {
        let zip = |a: Rgba, b: Rgba, f: fn(f32, f32) -> f32| {
            let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (a, b);
            [f(ar, br), f(ag, bg), f(ab, bb), f(aa, ba)]
        };
        match operation {
            Operation::Move(a) => self.read(a),
            Operation::Bump(a, b) => {
                let ([ar, ag, ab, aa], [du, dv, _, _]) = (self.read(a), self.read(b));
                let [m00, m01, m10, m11] = bump;
                [ar + m00 * du + m10 * dv, ag + m01 * du + m11 * dv, ab, aa]
            }
            Operation::Add(a, b) => zip(self.read(a), self.read(b), |a, b| a + b),
            Operation::Subtract(a, b) => zip(self.read(a), self.read(b), |a, b| a - b),
            Operation::Multiply(a, b) => zip(self.read(a), self.read(b), |a, b| a * b),
            Operation::MultiplyAdd(a, b, c) => zip(zip(self.read(a), self.read(b), |a, b| a * b), self.read(c), |product, c| product + c),
            Operation::Dot3(a, b) => {
                let ([ar, ag, ab, _], [br, bg, bb, _]) = (self.read(a), self.read(b));
                [ar * br + ag * bg + ab * bb; 4]
            }
            Operation::Dot4(a, b) => {
                let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (self.read(a), self.read(b));
                [ar * br + ag * bg + ab * bb + aa * ba; 4]
            }
            Operation::Interpolate(a, b, c) => {
                let (share, first, second) = (self.read(a), self.read(b), self.read(c));
                zip(zip(share, first, |share, first| share * first), zip(share, second, |share, second| (1.0 - share) * second), |a, b| a + b)
            }
            Operation::Above(a, b, c) => choose(self.read(a), self.read(b), self.read(c), |test| test > 0.5),
            Operation::Positive(a, b, c) => choose(self.read(a), self.read(b), self.read(c), |test| test >= 0.0),
        }
    }

    /// 段 `stage` の、先に読んだ値 `held` を `lookup` で使う命令の答え。
    fn dependent(&self, phase: usize, stage: usize, held: Rgba, lookup: Lookup, inputs: &impl Inputs) -> Rgba {
        let [r, g, b, a] = held;
        let at = |u: f32, v: f32| inputs.sample(phase, stage, Place::At([f64::from(u), f64::from(v)]));
        let dot = |row: usize| {
            let [u, v, w] = inputs.coordinates(row);
            u * r + v * g + w * b
        };
        let rows3 = || [dot(stage.saturating_sub(2)), dot(stage.saturating_sub(1)), dot(stage)];
        match lookup {
            Lookup::Bump { lit } => {
                let (matrix, [scale, offset]) = inputs.bump(stage);
                let [m00, m01, m10, m11] = matrix.map(f64::from);
                let (du, dv) = (f64::from(r), f64::from(g));
                // 固定機能の凹凸の段とは、行列の読む向きが逆 (docs/measured/d3d8.md)。
                let read = inputs.sample(phase, stage, Place::Moved([m00 * du + m01 * dv, m10 * du + m11 * dv]));
                if !lit {
                    return read;
                }
                // texbeml の明るさの元は読んだ値でなく、書く段の三つ目の座標。止めずに 4 成分に掛ける (D3D8.PS.BEML)。
                let [_, _, third] = inputs.coordinates(stage);
                let light = third * scale + offset;
                read.map(|value| value * light)
            }
            Lookup::AlphaRed => at(a, r),
            Lookup::GreenBlue => at(g, b),
            Lookup::RedGreen => at(r, g),
            Lookup::DotAlong => at(dot(stage), 0.0),
            Lookup::Dot => [dot(stage); 4],
            Lookup::Rows2 => at(dot(stage.saturating_sub(1)), dot(stage)),
            Lookup::Rows3 => {
                let [u, v, _] = rows3();
                at(u, v)
            }
            Lookup::Product => {
                let [u, v, w] = rows3();
                [u, v, w, 1.0]
            }
            Lookup::Mirrored(constant) => {
                let [ex, ey, ez, _] = self.constants.get(constant).copied().absent_default(Absent::PastEnd);
                mirrored(rows3(), [ex, ey, ez], at)
            }
            Lookup::Viewed => mirrored(rows3(), [1.0; 3], at),
        }
    }

    /// 命令 `step` の、倍率と飽和を掛けた答え。
    fn made(&self, step: Step, inputs: &impl Inputs) -> Rgba {
        let bump = match step.to {
            Register::Temp(index) => inputs.bump(index).0,
            Register::Color(_) | Register::Constant(_) | Register::Texture(_) => [0.0; 4],
        };
        self.evaluate(step.operation, bump).map(|part| {
            let scaled = part * step.scale.factor();
            if step.saturate { scaled.clamp(0.0, 1.0) } else { scaled }
        })
    }

    /// ps_1_4 の座標の引数の値。割るなら横と縦を三つ目で割る。
    fn coordinate(&self, source: TexSource, inputs: &impl Inputs) -> [f32; 3] {
        let [x, y, z, w] = match source.from {
            TexOrigin::Set(set) => inputs.raw(set),
            TexOrigin::Temp(index) => self.temps.get(index).copied().absent_default(Absent::PastEnd),
        };
        let third = if source.fourth { w } else { z };
        if source.divide { [x / third, y / third, third] } else { [x, y, third] }
    }

    /// テクスチャの命令を一つ実行する。捨てる画素は `false`。
    fn fetch(&mut self, phase: usize, fetch: Fetch, inputs: &impl Inputs) -> bool {
        match fetch {
            Fetch::Sample { to, stage } => self.write(to, inputs.sample(phase, stage, Place::Own)),
            Fetch::Coordinate { to, stage } => {
                let [u, v, w] = inputs.coordinates(stage).map(|part| part.clamp(0.0, 1.0));
                self.write(to, [u, v, w, 1.0]);
            }
            Fetch::Load { to, stage, source } => {
                let [u, v, _] = self.coordinate(source, inputs);
                self.write(to, inputs.sample(phase, stage, Place::At([f64::from(u), f64::from(v)])));
            }
            Fetch::Copy { to, source } => {
                let [u, v, w] = self.coordinate(source, inputs);
                self.write(to, [u, v, w, 0.0]);
            }
            Fetch::Dependent { to, stage, source, lookup } => {
                let made = self.dependent(phase, stage, self.read(source), lookup, inputs);
                self.write(to, made);
            }
            Fetch::Kill { stage } => return !inputs.coordinates(stage).iter().any(|part| *part < 0.0),
            Fetch::DepthRows { stage, source } => {
                let [r, g, b, _] = self.read(source);
                let dot = |row: usize| {
                    let [u, v, w] = inputs.coordinates(row);
                    u * r + v * g + w * b
                };
                self.depth = Some(ratio(dot(stage.saturating_sub(1)), dot(stage)));
            }
            Fetch::DepthRatio(index) => {
                let [r, g, _, _] = self.temps.get(index).copied().absent_default(Absent::PastEnd);
                self.depth = Some(ratio(r, g));
            }
            Fetch::KillTemp(index) => {
                let [r, g, b, _] = self.temps.get(index).copied().absent_default(Absent::PastEnd);
                return ![r, g, b].iter().any(|part| *part < 0.0);
            }
        }
        true
    }

    /// 命令の並びを順に実行する。捨てる画素は `false`。
    fn phase(&mut self, phase: usize, fetches: &[Fetch], steps: &[Issue], inputs: &impl Inputs) -> bool {
        for fetch in fetches {
            if !self.fetch(phase, *fetch, inputs) {
                return false;
            }
        }
        for issue in steps {
            let first = self.made(issue.first, inputs);
            let second = issue.second.map(|step| (step, self.made(step, inputs)));
            self.store(issue.first, first);
            if let Some((step, made)) = second {
                self.store(step, made);
            }
        }
        true
    }

    /// 命令 `step` の書く成分に `made` を置く。
    fn store(&mut self, step: Step, made: Rgba) {
        let mut merged = self.read(Operand { register: step.to, replicate: None, modifier: Modifier::Plain });
        for (index, (slot, part)) in merged.iter_mut().zip(made).enumerate() {
            if step.mask >> index & 1 != 0 {
                *slot = part;
            }
        }
        self.write(step.to, merged);
    }

    fn write(&mut self, to: Register, value: Rgba) {
        // 二つの配列の可変の参照を一つにまとめると Flux が内部エラーで止まるので、配列ごとに書く。
        match to {
            Register::Temp(index) => {
                if let Some(slot) = self.temps.get_mut(index) {
                    *slot = value;
                }
            }
            Register::Texture(index) => {
                if let Some(slot) = self.textures.get_mut(index) {
                    *slot = value;
                }
            }
            Register::Color(_) | Register::Constant(_) => {}
        }
    }
}

/// 成分ごとに、`test` の通る `test_by` なら `yes`、他は `no`。
fn choose([tr, tg, tb, ta]: Rgba, [yr, yg, yb, ya]: Rgba, [nr, ng, nb, na]: Rgba, test: fn(f32) -> bool) -> Rgba {
    let pick = |t: f32, yes: f32, no: f32| if test(t) { yes } else { no };
    [pick(tr, yr, nr), pick(tg, yg, ng), pick(tb, yb, nb), pick(ta, ya, na)]
}

impl PixelProgram {
    /// 画素の奥行を書く命令があるか。
    ///
    /// # 契約
    /// - 後: texdepth か texm3x2depth があれば真 @test(sake::guests d3d8psz::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn deepens(&self) -> bool {
        self.fetches.iter().chain(&self.later.fetches).any(|fetch| matches!(fetch, Fetch::DepthRows { .. } | Fetch::DepthRatio(_)))
    }

    /// 画素を捨てる命令があるか。
    ///
    /// # 契約
    /// - 後: texkill があれば真 @test(sake::guests d3d8psco::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn kills(&self) -> bool {
        self.fetches.iter().chain(&self.later.fetches).any(|fetch| matches!(fetch, Fetch::Kill { .. } | Fetch::KillTemp(_)))
    }

    /// 頂点の色 `colors`、定数 `constants`、段の値 `inputs` の画素の色。
    ///
    /// # 契約
    /// - 後: 命令を順に計算した r0 を 0 から 1 で止めた値。texkill の捨てる画素は `None` @test(sake::guests d3d8ps::the_default_host_matches_windows) @test(sake::guests d3d8psco::the_default_host_matches_windows)
    pub(super) fn run(&self, colors: [Rgba; 2], constants: &[Rgba; CONSTANTS], inputs: &impl Inputs) -> Option<Shade> {
        let mut held = *constants;
        for (index, value) in &self.defined {
            if let Some(slot) = held.get_mut(*index) {
                *slot = *value;
            }
        }
        // 定数は -1 から 1 で読む。一時の値は止めない。
        let held = held.map(|constant| constant.map(|part| part.clamp(-1.0, 1.0)));
        let mut machine = Machine { temps: [[0.0; 4]; TEMPS], textures: [[0.0; 4]; SAMPLERS], colors, constants: &held, depth: None };
        if !machine.phase(0, &self.fetches, &self.steps, inputs) || !machine.phase(1, &self.later.fetches, &self.later.steps, inputs) {
            return None;
        }
        Some(Shade { color: machine.temps.first().copied().absent_default(Absent::Empty).map(|part| part.clamp(0.0, 1.0)), depth: machine.depth })
    }
}
