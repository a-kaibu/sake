//! 画素シェーダー (ps_1_x) の実行する形。版の語の読み取りと受ける形の検査は装置の側が持ち、ここは解いた命令を一画素ずつ計算する。

use sake_num::{Absent, OrAbsent as _};

use super::color::Rgba;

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
    /// texcrd: 段の座標を赤緑青にそのまま置く。
    Copy {
        /// 書く r#。
        to: Register,
        /// 座標の番号。
        stage: usize,
    },
    /// texkill: 段の座標に負の成分があれば画素を捨てる。
    Kill {
        /// 座標の番号。
        stage: usize,
    },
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
}

/// 一画素の計算のレジスター。
struct Machine<'a> {
    temps: [Rgba; TEMPS],
    textures: [Rgba; SAMPLERS],
    colors: [Rgba; 2],
    constants: &'a [Rgba; CONSTANTS],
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

    fn evaluate(&self, operation: Operation) -> Rgba {
        let zip = |a: Rgba, b: Rgba, f: fn(f32, f32) -> f32| {
            let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (a, b);
            [f(ar, br), f(ag, bg), f(ab, bb), f(aa, ba)]
        };
        match operation {
            Operation::Move(a) => self.read(a),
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

    /// 命令 `step` の、倍率と飽和を掛けた答え。
    fn made(&self, step: Step) -> Rgba {
        self.evaluate(step.operation).map(|part| {
            let scaled = part * step.scale.factor();
            if step.saturate { scaled.clamp(0.0, 1.0) } else { scaled }
        })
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
    /// 画素を捨てる命令があるか。
    ///
    /// # 契約
    /// - 後: texkill があれば真 @test(sake::guests d3d8psco::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn kills(&self) -> bool {
        self.fetches.iter().any(|fetch| matches!(fetch, Fetch::Kill { .. }))
    }

    /// 頂点の色 `colors`、定数 `constants`、段のテクスチャの標本 `sample` と座標 `coordinates` の画素の色。
    ///
    /// # 契約
    /// - 後: 命令を順に計算した r0 を 0 から 1 で止めた値。texkill の捨てる画素は `None` @test(sake::guests d3d8ps::the_default_host_matches_windows) @test(sake::guests d3d8psco::the_default_host_matches_windows)
    pub(super) fn run(&self, colors: [Rgba; 2], constants: &[Rgba; CONSTANTS], sample: impl Fn(usize) -> Rgba, coordinates: impl Fn(usize) -> [f32; 2]) -> Option<Rgba> {
        let mut held = *constants;
        for (index, value) in &self.defined {
            if let Some(slot) = held.get_mut(*index) {
                *slot = *value;
            }
        }
        // 定数は -1 から 1 で読む。一時の値は止めない。
        let held = held.map(|constant| constant.map(|part| part.clamp(-1.0, 1.0)));
        let mut machine = Machine { temps: [[0.0; 4]; TEMPS], textures: [[0.0; 4]; SAMPLERS], colors, constants: &held };
        for fetch in &self.fetches {
            match *fetch {
                Fetch::Sample { to, stage } => machine.write(to, sample(stage)),
                Fetch::Coordinate { to, stage } => {
                    let [u, v] = coordinates(stage);
                    machine.write(to, [u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), 0.0, 1.0]);
                }
                Fetch::Copy { to, stage } => {
                    let [u, v] = coordinates(stage);
                    machine.write(to, [u, v, 0.0, 0.0]);
                }
                Fetch::Kill { stage } => {
                    let [u, v] = coordinates(stage);
                    if u < 0.0 || v < 0.0 {
                        return None;
                    }
                }
            }
        }
        for issue in &self.steps {
            let first = machine.made(issue.first);
            let second = issue.second.map(|step| (step, machine.made(step)));
            machine.store(issue.first, first);
            if let Some((step, made)) = second {
                machine.store(step, made);
            }
        }
        Some(machine.temps.first().copied().absent_default(Absent::Empty).map(|part| part.clamp(0.0, 1.0)))
    }
}
