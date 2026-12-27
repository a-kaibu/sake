//! 命令の列の形。

use super::*;

/// レジスターの成分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    /// x。
    X,
    /// y。
    Y,
    /// z。
    Z,
    /// w。
    W,
}

impl Lane {
    pub(super) const fn of(bits: u32) -> Lane {
        match bits & 3 {
            0 => Lane::X,
            1 => Lane::Y,
            2 => Lane::Z,
            _ => Lane::W,
        }
    }

    /// 成分の組の桁。
    pub(super) const fn bit(self) -> u8 {
        match self {
            Lane::X => 0b0001,
            Lane::Y => 0b0010,
            Lane::Z => 0b0100,
            Lane::W => 0b1000,
        }
    }

    pub(super) const fn pick(self, value: Value) -> f32 {
        let [x, y, z, w] = value;
        match self {
            Lane::X => x,
            Lane::Y => y,
            Lane::Z => z,
            Lane::W => w,
        }
    }
}

/// 書く成分の組 (下の桁から x, y, z, w)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mask(pub(super) u8);

impl Mask {
    /// `old` の、組の成分を `new` に置き換えた値。
    pub(super) fn merge(self, old: Value, new: Value) -> Value {
        let mut merged = old;
        for (index, (slot, value)) in merged.iter_mut().zip(new).enumerate() {
            if self.0 >> index & 1 != 0 {
                *slot = value;
            }
        }
        merged
    }
}

/// 読むレジスター。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Register {
    /// r#。
    Temp(usize),
    /// v#。
    Input(usize),
    /// c#。
    Constant(usize),
    /// c[a0.x + #]。
    Relative(usize),
}

impl Register {
    /// `step` 個先の定数。定数でなければ `None`。
    pub(super) fn offset(self, step: usize) -> Option<Register> {
        match self {
            Register::Constant(index) => index.checked_add(step).filter(|index| *index < CONSTANTS).map(Register::Constant),
            Register::Relative(index) => index.checked_add(step).map(Register::Relative),
            Register::Temp(_) | Register::Input(_) => None,
        }
    }
}

/// 読む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub(super) register: Register,
    pub(super) swizzle: [Lane; 4],
    pub(super) negate: bool,
}

/// 書き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// r#。
    Temp(usize),
    /// oPos。
    Position,
    /// oFog。
    Fog,
    /// oPts。
    PointSize,
    /// oD0・oD1。
    Color(usize),
    /// oT#。
    Coordinate(usize),
}

/// 書き先と書く成分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dest {
    pub(super) target: Target,
    pub(super) mask: Mask,
}

/// 引数が一つの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// mov。
    Move,
    /// rcp。
    Reciprocal,
    /// rsq。
    ReciprocalRoot,
    /// exp。
    Exponent,
    /// log。
    Logarithm,
    /// lit。
    Light,
    /// frc。
    Fraction,
    /// expp。
    PartialExponent,
    /// logp。
    PartialLogarithm,
}

/// 引数が二つの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    /// add。
    Add,
    /// mul。
    Multiply,
    /// dp3。
    Dot3,
    /// dp4。
    Dot4,
    /// min。
    Minimum,
    /// max。
    Maximum,
    /// slt。
    Less,
    /// sge。
    NotLess,
    /// dst。
    Distance,
}

/// 行列の掛け算の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    /// m4x4。
    By4x4,
    /// m4x3。
    By4x3,
    /// m3x4。
    By3x4,
    /// m3x3。
    By3x3,
    /// m3x2。
    By3x2,
}

impl Matrix {
    /// (内積の引数の成分の数, 行の数)。
    pub(super) const fn shape(self) -> (usize, usize) {
        match self {
            Matrix::By4x4 => (4, 4),
            Matrix::By4x3 => (4, 3),
            Matrix::By3x4 => (3, 4),
            Matrix::By3x3 => (3, 3),
            Matrix::By3x2 => (3, 2),
        }
    }
}

/// 一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instruction {
    /// nop。
    Nothing,
    /// 引数が一つ。
    Unary(Unary, Dest, Source),
    /// 引数が二つ。
    Binary(Binary, Dest, Source, Source),
    /// mad。
    MultiplyAdd(Dest, Source, Source, Source),
    /// 行列の掛け算。二つ目の引数は行の初めの定数。
    Matrix(Matrix, Dest, Source, Source),
    /// mov a0.x。
    Address(Source),
}

/// 読み終えた頂点シェーダー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub(super) code: Vec<Instruction>,
}

/// 出力の一つ。書いていない成分は 0。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Output {
    /// 値。
    pub value: Value,
    /// 書いた成分 (下の桁から x, y, z, w)。
    pub written: u8,
}

/// 頂点シェーダーの全ての出力。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outputs {
    /// oPos。
    pub position: Output,
    /// oFog。
    pub fog: Output,
    /// oPts。
    pub point_size: Output,
    /// oD0・oD1。
    pub colors: [Output; COLORS],
    /// oT0 から oT7。
    pub coordinates: [Output; COORDINATES],
}

impl Output {
    /// 成分の組 `mask` に `value` を書く。
    pub(super) fn put(&mut self, mask: Mask, value: Value) {
        self.value = mask.merge(self.value, value);
        self.written |= mask.0;
    }
}
