//! 組み込み関数。

use sake_num::{Absent, OrAbsent as _};

use crate::Refusal;
use crate::tree::{Binary, Expr};
use crate::lower::code::{Cell, Op, Step};
use crate::lower::convert::{Sort, sort_of};
use crate::lower::{Lower, Stuck};
use crate::lower::flush::{chosen_zeros, folded_value};
mod composed;
mod curves;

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
#[flux_rs::spec(fn(&[Cell]) -> Vec<Cell>)]
fn minus(cells: &[Cell]) -> Vec<Cell> {
    cells.iter().map(|cell| cell.negate()).collect()
}

/// 絶対値。
///
/// # 契約
/// - 後: 成分ごとの、符号を除いた値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
        if name == "asfloat" {
            return Ok(folded_value(chosen_zeros(&self.build, a.to_vec())));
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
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
}
