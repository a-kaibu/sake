//! 組み込み関数。

use sake_num::{Absent, OrAbsent as _};

use crate::Refusal;
use crate::tree::{Binary, Expr};
use crate::lower::code::{Cell, Op, Step};
use crate::lower::convert::{Sort, sort_of};
use crate::lower::{Lower, Stuck};

/// 1.0。
const ONE: Cell = Cell::real(1.0);
/// 0。
const ZERO: Cell = Cell::word(0);
/// 0.5。
const HALF: Cell = Cell::real(0.5);
/// -2.0。
const TWICE: Cell = Cell::real(-2.0);
/// log2(e)。
const LOG2_E: Cell = Cell::word(0x3fb8_aa3b);
/// π/2。
const QUARTER: Cell = Cell::word(0x3fc9_0fdb);
/// π。
const TURN: Cell = Cell::word(0x4049_0fdb);
/// acos の多項式。
const ACOS: [Cell; 4] = [Cell::word(0xbc99_6e30), Cell::word(0x3d98_1627), Cell::word(0xbe59_3484), Cell::word(0x3fc9_0da4)];
/// atan の多項式。
const ATAN: [Cell; 5] =
    [Cell::word(0x3caa_ae5f), Cell::word(0xbdae_5a36), Cell::word(0x3e38_76e2), Cell::word(0xbea9_1d04), Cell::word(0x3f7f_f738)];

/// 符号を変える。
///
/// # 契約
/// - 後: 符号を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> Vec<Cell>)]
fn minus(cells: &[Cell]) -> Vec<Cell> {
    cells.iter().map(|cell| cell.negate()).collect()
}

/// 絶対値。
///
/// # 契約
/// - 後: 成分ごとの、符号を除いた値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Cell]) -> Vec<Cell>)]
fn size(cells: &[Cell]) -> Vec<Cell> {
    cells.iter().map(|cell| cell.positive()).collect()
}

impl Lower<'_> {
    /// 組み込み関数 `name` を引数 `all` で呼ぶ。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 組み込み関数 `name` を引数 `all` で呼ぶ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, &[Expr], &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn intrinsic(&mut self, name: &'static str, all: &[Expr], expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        if let Some(made) = self.special(name, all, expr)? {
            return Ok(made);
        }
        let mut given = Vec::new();
        for one in all {
            given.push(self.read(one)?);
        }
        let sort = all.first().map(|own| sort_of(&own.kind)).absent(Absent::Empty, Sort::Real);
        let empty: &[Cell] = &[];
        let at = |index: usize| given.get(index).map(Vec::as_slice).absent(Absent::PastEnd, empty);
        let (a, b, c) = (at(0), at(1), at(2));
        self.doubted(name, sort, a, b, expr.place);
        if matches!(name, "ddx" | "ddy" | "fwidth" | "ddx_coarse" | "ddy_coarse" | "ddx_fine" | "ddy_fine") {
            self.slopes.push(expr.place);
            if sort == Sort::Real && a.iter().all(|&cell| !self.varies(cell, true)) {
                return Ok(vec![ZERO; a.len()]);
            }
        }
        if sort != Sort::Real && let Some(made) = self.integral(name, sort, [a, b, c]) {
            return Ok(made);
        }
        let kind = all.first().map(|own| &own.kind);
        match (name, kind) {
            ("mul", Some(kind)) => return Ok(self.product([kind, all.get(1).map(|own| &own.kind).absent(Absent::PastEnd, kind)], a, b)),
            ("transpose", Some(kind)) => return Ok(Self::transposed(kind, a)),
            ("determinant", Some(kind)) => return self.determinant(kind, a),
            _ => {}
        }
        if let Some(made) = self.simple(name, a, b, c) {
            return Ok(made);
        }
        if let Some(made) = self.curved(name, a, b) {
            return Ok(made);
        }
        self.composed(name, a, b, c).ok_or(Stuck::Refused(Refusal::ShaderIntrinsic))
    }

    /// 整数の組み込み関数。小数と同じなら無い。
    ///
    /// # 契約
    /// - 拒む: 小数と同じなら `None`
    /// - 後: 整数の組み込み関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, Sort, [&[Cell]; 3]) -> Option<Vec<Cell>>)]
    fn integral(&mut self, name: &str, sort: Sort, all: [&[Cell]; 3]) -> Option<Vec<Cell>> {
        let [a, b, c] = all;
        let signed = sort != Sort::Uint;
        let (least, most) = if signed { (Op::IMIN, Op::IMAX) } else { (Op::UMIN, Op::UMAX) };
        let build = &mut self.build;
        Some(match name {
            "abs" if signed => {
                let other: Vec<Cell> = a.iter().map(|cell| cell.minus()).collect();
                build.each(Op::IMAX, &[a, &other])
            }
            "min" => build.each(least, &[a, b]),
            "max" => build.each(most, &[a, b]),
            "clamp" => {
                let low = build.each(most, &[a, b]);
                build.each(least, &[&low, c])
            }
            "sign" if signed => {
                let (up, down) = (build.each(Op::ILT, &[&[ZERO], a]), build.each(Op::ILT, &[a, &[ZERO]]));
                let up: Vec<Cell> = up.iter().map(|cell| cell.minus()).collect();
                build.each(Op::IADD, &[&down, &up])
            }
            "sign" => build.each(Op::UMIN, &[a, &[Cell::word(1)]]),
            "mad" => build.each(Op::IMAD, &[a, b, c]),
            "dot" => vec![self.dot(sort, a, b)],
            "countbits" => build.each(Op::COUNTBITS, &[a]),
            "reversebits" => build.each(Op::BFREV, &[a]),
            "firstbitlow" => build.each(Op::FIRSTBIT_LO, &[a]),
            "firstbithigh" => {
                let found = build.each(if signed { Op::FIRSTBIT_SHI } else { Op::FIRSTBIT_HI }, &[a]);
                let other: Vec<Cell> = found.iter().map(|cell| cell.minus()).collect();
                let turned = build.each(Op::IADD, &[&other, &[Cell::word(31)]]);
                if signed {
                    let none = build.each(Op::IEQ, &[&found, &[Cell::word(u32::MAX)]]);
                    build.each(Op::MOVC, &[&none, &[Cell::word(u32::MAX)], &turned])
                } else {
                    build.each(Op::MOVC, &[a, &turned, &[Cell::word(u32::MAX)]])
                }
            }
            "f16tof32" => build.widened(a),
            "asfloat" => a.iter().map(|cell| if cell.as_real().is_some_and(|value| value == 0.0 || value.is_subnormal()) { ZERO } else { *cell }).collect(),
            "abs" | "asint" | "asuint" => a.to_vec(),
            "all" => {
                let own = self.logic(a);
                vec![self.folded(Op::AND, &own)]
            }
            "any" => vec![self.folded(Op::OR, a)],
            _ => return None,
        })
    }

    /// 全部の成分を `op` で1つにする。
    ///
    /// # 契約
    /// - 後: 全部の成分を `op` で1つにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, &[Cell]) -> Cell)]
    pub(super) fn folded(&mut self, op: Op, cells: &[Cell]) -> Cell {
        let mut own = cells.to_vec();
        while own.len() > 1 {
            let half = own.len().saturating_sub(own.len() / 2);
            let Some((low, high)) = own.split_at_checked(half) else { break };
            let mut made = self.build.each(op, &[low.get(..high.len()).absent(Absent::PastEnd, low), high]);
            made.extend(low.get(high.len()..).absent(Absent::PastEnd, &[]));
            own = made;
        }
        Cell::at(&own, 0)
    }

    /// 命令1つか2つの組み込み関数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 命令1つか2つの組み込み関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, &[Cell], &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn simple(&mut self, name: &str, a: &[Cell], b: &[Cell], c: &[Cell]) -> Option<Vec<Cell>> {
        let one = match name {
            "ceil" => Op::ROUND_PI,
            "floor" => Op::ROUND_NI,
            "round" => Op::ROUND_NE,
            "trunc" => Op::ROUND_Z,
            "frac" => Op::FRC,
            "exp2" => Op::EXP,
            "log2" => Op::LOG,
            "sqrt" => Op::SQRT,
            "rsqrt" => Op::RSQ,
            "rcp" => Op::RCP,
            "f32tof16" => return Some(self.build.narrowed(a)),
            "ddx" => self.slope(Op::DERIV_X, Op::DERIV_X_COARSE),
            "ddy" => self.slope(Op::DERIV_Y, Op::DERIV_Y_COARSE),
            "ddx_coarse" => Op::DERIV_X_COARSE,
            "ddx_fine" => Op::DERIV_X_FINE,
            "ddy_coarse" => Op::DERIV_Y_COARSE,
            "ddy_fine" => Op::DERIV_Y_FINE,
            _ => {
                let build = &mut self.build;
                return Some(match name {
                    "abs" => a.iter().map(|&cell| if build.square(cell) { cell } else { cell.positive() }).collect(),
                    "min" => build.each(Op::MIN, &[a, b]),
                    "max" => build.each(Op::MAX, &[a, b]),
                    "clamp" => {
                        let low = build.each(Op::MAX, &[a, b]);
                        build.each(Op::MIN, &[&low, c])
                    }
                    "mad" | "fma" => build.mad([a, b, c]),
                    "saturate" => build.clamped(Op::MOV, &[a]),
                    "dot" => vec![self.dot(Sort::Real, a, b)],
                    "cross" => self.cross(a, b),
                    "asint" | "asuint" => build.bits(a),
                    "isfinite" => vec![Cell::word(u32::MAX); a.len()],
                    "isnan" => vec![ZERO; a.len()],
                    "isinf" => {
                        let own = build.bits(a);
                        let own = build.each(Op::AND, &[&own, &[Cell::word(0x7fff_ffff)]]);
                        build.each(Op::IEQ, &[&own, &[Cell::word(0x7f80_0000)]])
                    }
                    "all" => {
                        let own = self.folded(Op::MUL, a);
                        self.build.each(Op::NE, &[&[own], &[ZERO]])
                    }
                    "any" => {
                        let own = self.dot(Sort::Real, a, a);
                        self.build.each(Op::NE, &[&[own], &[ZERO]])
                    }
                    "step" => build.each(Op::GE, &[b, a]).into_iter().collect::<Vec<_>>(),
                    _ => return None,
                })
                .map(|cells| if name == "step" { self.build.each(Op::MOVC, &[&cells, &[ONE], &[ZERO]]) } else { cells });
            }
        };
        Some(self.build.each(one, &[a]))
    }

    /// 隣の画素との差の命令: 4 では `old`、5 では `new`。
    ///
    /// # 契約
    /// - 後: 隣の画素との差の命令: 4 では `old`、5 では `new` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Op, Op) -> Op)]
    const fn slope(&self, old: Op, new: Op) -> Op {
        if self.target.major < 5 { old } else { new }
    }

    /// 多項式。`at` を掛けては足す。
    ///
    /// # 契約
    /// - 後: 多項式。`at` を掛けては足す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell], bool) -> Vec<Cell>)]
    fn polynomial(&mut self, at: &[Cell], parts: &[Cell], first: bool) -> Vec<Cell> {
        let Some((&head, rest)) = parts.split_first() else { return Vec::new() };
        let mut own = vec![head];
        for &part in rest {
            own = if first { self.build.each(Op::MAD, &[at, &own, &[part]]) } else { self.build.each(Op::MAD, &[&own, at, &[part]]) };
        }
        own
    }

    /// 三角関数と指数の組み込み関数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 三角関数と指数の組み込み関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn curved(&mut self, name: &str, a: &[Cell], b: &[Cell]) -> Option<Vec<Cell>> {
        if let Some(known) = a.iter().map(|cell| crate::lower::constant::curve(name, cell.as_real()?).map(Cell::real)).collect() {
            return Some(known);
        }
        Some(match name {
            "sin" => {
                let [sin, _] = self.build.pair(Op::SINCOS, &[a]);
                sin
            }
            "cos" => {
                let [_, cos] = self.build.pair(Op::SINCOS, &[a]);
                cos
            }
            "tan" => {
                let [sin, cos] = self.build.pair(Op::SINCOS, &[a]);
                self.build.each(Op::DIV, &[&sin, &cos])
            }
            "acos" => self.acos(a),
            "asin" => {
                let own = self.acos(a);
                self.build.each(Op::ADD, &[&minus(&own), &[QUARTER]])
            }
            "atan" => {
                let one = vec![ONE; a.len()];
                let own = self.angle(a, &one);
                let low = self.build.each(Op::MIN, &[a, &one]);
                let turned = self.build.each(Op::LT, &[&low, &minus(&low)]);
                self.build.each(Op::MOVC, &[&turned, &minus(&own), &own])
            }
            "atan2" => {
                let own = self.angle(a, b);
                let back = self.build.each(Op::LT, &[b, &minus(b)]);
                let back = self.build.each(Op::AND, &[&back, &[TURN.negate()]]);
                let own = self.build.each(Op::ADD, &[&own, &back]);
                let low = self.build.each(Op::MIN, &[a, b]);
                let low = self.build.each(Op::LT, &[&low, &minus(&low)]);
                let high = self.build.each(Op::MAX, &[a, b]);
                let high = self.build.each(Op::GE, &[&high, &minus(&high)]);
                let both = self.build.each(Op::AND, &[&low, &high]);
                self.build.each(Op::MOVC, &[&both, &minus(&own), &own])
            }
            "exp" => {
                let own = self.build.each(Op::MUL, &[a, &[LOG2_E]]);
                self.build.each(Op::EXP, &[&own])
            }
            "log" | "log10" => {
                let own = self.build.each(Op::LOG, &[a]);
                let scale = if name == "log" { 0x3f31_7218 } else { 0x3e9a_209b };
                self.build.each(Op::MUL, &[&own, &[Cell::word(scale)]])
            }
            "pow" => self.build.power_of(a, b),
            "ldexp" => {
                let own = self.build.each(Op::EXP, &[b]);
                self.build.each(Op::MUL, &[&own, a])
            }
            "sinh" | "cosh" | "tanh" => {
                let own = self.build.each(Op::MUL, &[a, &[LOG2_E]]);
                let (up, down) = (self.build.each(Op::EXP, &[&own]), self.build.each(Op::EXP, &[&minus(&own)]));
                if name == "tanh" {
                    let whole = self.build.each(Op::ADD, &[&up, &down]);
                    let part = self.build.each(Op::ADD, &[&up, &minus(&down)]);
                    let over = self.build.each(Op::DIV, &[&[ONE], &whole]);
                    return Some(self.build.each(Op::MUL, &[&part, &over]));
                }
                let down = if name == "sinh" { minus(&down) } else { down };
                let sum = self.build.each(Op::ADD, &[&up, &down]);
                self.build.each(Op::MUL, &[&sum, &[HALF]])
            }
            _ => return None,
        })
    }

    /// acos
    ///
    /// # 契約
    /// - 後: 実機と同じ多項式で近づけた逆余弦の命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    fn acos(&mut self, a: &[Cell]) -> Vec<Cell> {
        let own = self.polynomial(&size(a), &ACOS, false);
        let rest = self.build.each(Op::ADD, &[&minus(&size(a)), &[ONE]]);
        let rest = self.build.each(Op::SQRT, &[&rest]);
        let made = self.build.each(Op::MUL, &[&own, &rest]);
        let turned = self.build.each(Op::MAD, &[&made, &[TWICE], &[TURN]]);
        let below = self.build.each(Op::LT, &[a, &minus(a)]);
        let turned = self.build.each(Op::AND, &[&turned, &below]);
        self.build.each(Op::MAD, &[&own, &rest, &turned])
    }

    /// 0 から π/2 までの角度。
    ///
    /// # 契約
    /// - 後: 0 から π/2 までの角度 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    fn angle(&mut self, a: &[Cell], b: &[Cell]) -> Vec<Cell> {
        let (own, other) = (size(a), size(b));
        let most = self.build.each(Op::MAX, &[&own, &other]);
        let over = self.build.each(Op::DIV, &[&[ONE], &most]);
        let least = self.build.each(Op::MIN, &[&own, &other]);
        let part = self.build.each(Op::MUL, &[&least, &over]);
        let square = self.build.each(Op::MUL, &[&part, &part]);
        let made = self.polynomial(&square, &ATAN, true);
        let whole = self.build.each(Op::MUL, &[&part, &made]);
        let whole = self.build.each(Op::MAD, &[&whole, &[TWICE], &[QUARTER]]);
        let steep = self.build.each(Op::LT, &[&other, &own]);
        let whole = self.build.each(Op::AND, &[&whole, &steep]);
        self.build.each(Op::MAD, &[&part, &made, &whole])
    }

    /// いくつかの演算を組み合わせた組み込み関数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: いくつかの演算を組み合わせた組み込み関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, &[Cell], &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    fn composed(&mut self, name: &str, a: &[Cell], b: &[Cell], c: &[Cell]) -> Option<Vec<Cell>> {
        let real = Sort::Real;
        Some(match name {
            "degrees" => self.build.each(Op::MUL, &[a, &[Cell::word(0x4265_2ee1)]]),
            "radians" => self.build.each(Op::MUL, &[a, &[Cell::word(0x3c8e_fa35)]]),
            "length" if a.len() == 1 => size(a),
            "length" => {
                let own = self.dot(real, a, a);
                self.build.each(Op::SQRT, &[&[own]])
            }
            "distance" if a.len() == 1 => {
                let own = self.build.each(Op::ADD, &[&minus(a), b]);
                size(&own)
            }
            "distance" => {
                let own = self.binary(Binary::Subtract, real, a, b);
                return self.composed("length", &own, b, c);
            }
            "normalize" => {
                let own = self.dot(real, a, a);
                let own = self.build.each(Op::RSQ, &[&[own]]);
                self.build.each(Op::MUL, &[&own, a])
            }
            "sign" => {
                let (up, down) = (self.build.each(Op::LT, &[&[ZERO], a]), self.build.each(Op::LT, &[a, &[ZERO]]));
                let up: Vec<Cell> = up.iter().map(|cell| cell.minus()).collect();
                self.build.each(Op::IADD, &[&down, &up])
            }
            "fwidth" => {
                let (across, down) = (self.slope(Op::DERIV_X, Op::DERIV_X_COARSE), self.slope(Op::DERIV_Y, Op::DERIV_Y_COARSE));
                let (across, down) = (self.build.each(across, &[a]), self.build.each(down, &[a]));
                self.build.each(Op::ADD, &[&size(&across), &size(&down)])
            }
            "D3DCOLORtoUBYTE4" => {
                let order: Vec<Cell> = [2, 1, 0, 3].iter().filter_map(|&at| a.get::<usize>(at)).copied().collect();
                let own = self.build.each(Op::MUL, &[&order, &[Cell::word(0x437f_0080)]]);
                self.build.each(Op::FTOI, &[&own])
            }
            "fmod" if let Some(made) = crate::lower::constant::rest(a, b) => made,
            "fmod" => {
                let own = self.build.each(Op::DIV, &[a, b]);
                let up = self.build.each(Op::GE, &[&own, &minus(&own)]);
                let part = self.build.each(Op::FRC, &[&size(&own)]);
                let part = self.build.each(Op::MOVC, &[&up, &part, &minus(&part)]);
                self.build.each(Op::MUL, &[&part, b])
            }
            "reflect" => {
                let own = if let ([a], [b]) = (a, b) {
                    self.build.joined(Op::DP2, 1, &[&[*a, *a], &[*b, *b]])
                } else {
                    let own = self.dot(real, a, b);
                    self.build.each(Op::ADD, &[&[own], &[own]])
                };
                self.build.each(Op::MAD, &[b, &minus(&own), a])
            }
            "refract" => self.refracted(a, b, c),
            "faceforward" => {
                let own = self.dot(real, b, c);
                let own = self.build.each(Op::GE, &[&[own], &[ZERO]]);
                self.build.each(Op::MOVC, &[&own, &minus(a), a])
            }
            "lerp" => {
                let own = self.build.each(Op::ADD, &[&minus(a), b]);
                self.build.each(Op::MAD, &[c, &own, a])
            }
            "smoothstep" => {
                let own = self.build.each(Op::ADD, &[&minus(a), b]);
                let over = self.build.each(Op::DIV, &[&[ONE], &own]);
                let part = self.build.each(Op::ADD, &[&minus(a), c]);
                let part = self.build.clamped(Op::MUL, &[&part, &over]);
                let rest = self.build.each(Op::MAD, &[&part, &[TWICE], &[Cell::real(3.0)]]);
                let square = self.build.each(Op::MUL, &[&part, &part]);
                self.build.each(Op::MUL, &[&rest, &square])
            }
            "dst" => {
                let pick = |all: &[Cell], at: usize| Cell::spread(all, at);
                let own = self.build.each(Op::MUL, &[&[pick(a, 1)], &[pick(b, 1)]]);
                vec![ONE, Cell::at(&own, 0), pick(a, 2), pick(b, 3)]
            }
            "lit" => self.lit(a, b, c),
            _ => return None,
        })
    }

    /// `refract`
    ///
    /// # 契約
    /// - 後: 入る向き・法線・屈折の比から曲がった向きを作る命令の答え。全反射なら 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell], &[Cell]) -> Vec<Cell>)]
    fn refracted(&mut self, a: &[Cell], b: &[Cell], c: &[Cell]) -> Vec<Cell> {
        let square = self.build.each(Op::MUL, &[c, c]);
        let along = [self.dot(Sort::Real, a, b)];
        let rest = self.build.each(Op::MAD, &[&minus(&along), &along, &[ONE]]);
        let inside = self.build.each(Op::MAD, &[&minus(&square), &rest, &[ONE]]);
        let root = self.build.each(Op::SQRT, &[&inside]);
        let there = self.build.each(Op::GE, &[&inside, &[ZERO]]);
        let part = self.build.each(Op::MAD, &[c, &along, &root]);
        let part = self.build.each(Op::MUL, &[&part, b]);
        let made = self.build.each(Op::MAD, &[c, a, &minus(&part)]);
        self.build.each(Op::AND, &[&there, &made])
    }

    /// `lit`
    ///
    /// # 契約
    /// - 後: 環境・拡散・鏡面の光の係数と 1 の四つの成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell], &[Cell]) -> Vec<Cell>)]
    fn lit(&mut self, a: &[Cell], b: &[Cell], c: &[Cell]) -> Vec<Cell> {
        let (front, shiny) = (self.build.each(Op::GE, &[a, &[ZERO]]), self.build.each(Op::GE, &[b, &[ZERO]]));
        let both = self.build.each(Op::AND, &[&shiny, &front]);
        let power = self.build.each(Op::LOG, &[b]);
        let power = self.build.each(Op::MUL, &[&power, c]);
        let power = self.build.each(Op::EXP, &[&power]);
        let bright = self.build.each(Op::AND, &[&both, &power]);
        let near = self.build.each(Op::MAX, &[a, &[ZERO]]);
        [&[ONE][..], &near, &bright, &[ONE]].concat()
    }

    /// 条件 `cells` のどれかが 0 でなければ画素を捨てる。
    ///
    /// # 契約
    /// - 後: 条件 `cells` のどれかが 0 でなければ画素を捨てる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> ())]
    pub(super) fn clip(&mut self, cells: &[Cell]) {
        let below = self.build.each(Op::LT, &[cells, &[ZERO]]);
        let any = self.folded(Op::OR, &below);
        if any.as_word() != Some(0) {
            self.build.steps.push(Step::Discard(any, true));
        }
    }
}
