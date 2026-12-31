//! 画素シェーダー (ps_1_x) の実行する形。版の語の読み取りと受ける形の検査は装置の側が持ち、ここは解いた命令を一画素ずつ計算する。

mod machine;

use self::machine::Machine;

mod code;

pub use self::code::{Register, Modifier, Operand, Operation, Scale, Step, Issue, TexOrigin, TexSource, Fetch};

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
    /// 三つの内積で決めた座標。平らなテクスチャは前の二つを、立方体は三つを向きとして読む。
    Toward([f32; 3]),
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

/// 法線 `n` で視線 `e` を映した向き `2 (n・e) n - (n・n) e` の、向きで読んだ色。長さは法線の長さの二乗だけ伸びる。
fn mirrored([nx, ny, nz]: [f32; 3], [ex, ey, ez]: [f32; 3], at: impl Fn([f32; 3]) -> Rgba) -> Rgba {
    let (along, length) = (2.0 * (nx * ex + ny * ey + nz * ez), nx * nx + ny * ny + nz * nz);
    at([along * nx - length * ex, along * ny - length * ey, along * nz - length * ez])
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

    /// 段 `stage` を読む命令が、立方体と体積のテクスチャで画素を測ったものだけか。
    ///
    /// # 契約
    /// - 後: 段の座標か三つの内積の向きで読む命令だけなら真 @test(sake::guests d3d8pscube::the_default_host_matches_windows) @test(sake::guests d3d8psvolume::the_default_host_matches_windows)
    #[must_use]
    pub fn reads_directions(&self, stage: usize) -> bool {
        self.fetches.iter().chain(&self.later.fetches).all(|fetch| match *fetch {
            Fetch::Load { stage: read, .. } => read != stage,
            Fetch::Dependent { stage: read, lookup, .. } => read != stage || matches!(lookup, Lookup::Rows3 | Lookup::Mirrored(_) | Lookup::Viewed | Lookup::Dot | Lookup::Product),
            Fetch::Sample { .. } | Fetch::Coordinate { .. } | Fetch::Copy { .. } | Fetch::Kill { .. } | Fetch::KillTemp(_) | Fetch::DepthRows { .. } | Fetch::DepthRatio(_) => true,
        })
    }

    /// 段 `stage` を読むのが、段の座標そのままの命令だけか。
    ///
    /// # 契約
    /// - 後: 前の段の値から座標を作る読み方が無ければ真 @test(tests::a_stage_samples_its_own_coordinates_unless_it_depends)
    #[must_use]
    pub fn samples_its_own(&self, stage: usize) -> bool {
        !self.fetches.iter().chain(&self.later.fetches).any(|fetch| matches!(*fetch, Fetch::Dependent { stage: read, .. } if read == stage))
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
