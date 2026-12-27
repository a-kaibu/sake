//! vs_1_0 と vs_1_1 の頂点シェーダー。命令の形は型で分け、引数の数の合わない命令は作れない。
//!
//! 実機 (guest/d3d8vs.golden) が拒むもの: sub、一つの命令で二つの違う入力を読むこと、xyzw を書く frc、oPos を書かないもの、宣言に無い
//! 入力を読むもの。測っていない語は [`Fault::Unmeasured`]。

#[cfg(test)]
mod tests;

use std::num::TryFromIntError;
use sake_num::{Absent, OrAbsent};
use super::{DEF, Fault, Value, instructions, lane};

/// 定数のレジスターの数。
pub const CONSTANTS: usize = 96;
/// 一時レジスターの数。
pub const TEMPS: usize = 12;
/// 入力のレジスターの数。
pub const INPUTS: usize = 16;
/// 色の出力の数。
pub const COLORS: usize = 2;
/// テクスチャ座標の出力の数。
pub const COORDINATES: usize = 8;

/// 版の語。
const VERSIONS: [u32; 2] = [0xFFFE_0100, 0xFFFE_0101];
/// 引数の語の印。
const OPERAND: u32 = 0x8000_0000;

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
    const fn of(bits: u32) -> Lane {
        match bits & 3 {
            0 => Lane::X,
            1 => Lane::Y,
            2 => Lane::Z,
            _ => Lane::W,
        }
    }

    /// 成分の組の桁。
    const fn bit(self) -> u8 {
        match self {
            Lane::X => 0b0001,
            Lane::Y => 0b0010,
            Lane::Z => 0b0100,
            Lane::W => 0b1000,
        }
    }

    const fn pick(self, value: Value) -> f32 {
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
pub struct Mask(u8);

impl Mask {
    /// `old` の、組の成分を `new` に置き換えた値。
    fn merge(self, old: Value, new: Value) -> Value {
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
    fn offset(self, step: usize) -> Option<Register> {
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
    register: Register,
    swizzle: [Lane; 4],
    negate: bool,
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
    target: Target,
    mask: Mask,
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
    const fn shape(self) -> (usize, usize) {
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
    code: Vec<Instruction>,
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
    fn put(&mut self, mask: Mask, value: Value) {
        self.value = mask.merge(self.value, value);
        self.written |= mask.0;
    }
}

/// レジスターの集まり。
struct Machine<'a> {
    temps: [Value; TEMPS],
    address: f32,
    inputs: &'a [Value; INPUTS],
    constants: &'a [Value; CONSTANTS],
    outputs: Outputs,
}

impl Machine<'_> {
    fn read(&self, source: Source) -> Result<Value, Fault> {
        let value = match source.register {
            Register::Temp(index) => self.temps.get(index).copied(),
            Register::Input(index) => self.inputs.get(index).copied(),
            Register::Constant(index) => self.constants.get(index).copied(),
            Register::Relative(offset) => {
                // a0.x は切り下げた値。定数の外を読むときの答えは測っていない。
                let offset = match u16::try_from(offset) {
                    Ok(offset) => f32::from(offset),
                    Err(TryFromIntError { .. }) => f32::NAN,
                };
                let at = self.address + offset;
                (0..CONSTANTS).find(|index| u16::try_from(*index).is_ok_and(|index| f32::from(index) == at)).and_then(|index| self.constants.get(index).copied())
            }
        }
        .ok_or(Fault::Unmeasured)?;
        Ok(source.swizzle.map(|lane| if source.negate { -lane.pick(value) } else { lane.pick(value) }))
    }

    fn write(&mut self, dest: Dest, value: Value) -> Result<(), Fault> {
        match dest.target {
            Target::Temp(index) => {
                let slot = self.temps.get_mut(index).ok_or(Fault::Invalid)?;
                *slot = dest.mask.merge(*slot, value);
            }
            Target::Position => self.outputs.position.put(dest.mask, value),
            Target::Fog => self.outputs.fog.put(dest.mask, value),
            Target::PointSize => self.outputs.point_size.put(dest.mask, value),
            Target::Color(index) => self.outputs.colors.get_mut(index).ok_or(Fault::Invalid)?.put(dest.mask, value),
            Target::Coordinate(index) => self.outputs.coordinates.get_mut(index).ok_or(Fault::Invalid)?.put(dest.mask, value),
        }
        Ok(())
    }

    fn step(&mut self, instruction: Instruction) -> Result<(), Fault> {
        match instruction {
            Instruction::Nothing => Ok(()),
            Instruction::Unary(op, dest, a) => {
                let a = self.read(a)?;
                self.write(dest, unary(op, a))
            }
            Instruction::Binary(op, dest, a, b) => {
                let (a, b) = (self.read(a)?, self.read(b)?);
                self.write(dest, binary(op, a, b))
            }
            Instruction::MultiplyAdd(dest, a, b, c) => {
                let (a, b, c) = (self.read(a)?, self.read(b)?, self.read(c)?);
                let product = pairwise(a, b, lane::mul);
                self.write(dest, pairwise(product, c, lane::add))
            }
            Instruction::Matrix(shape, dest, a, first) => {
                let (width, rows) = shape.shape();
                let a = self.read(a)?;
                let mut result = [0.0; 4];
                for (row, slot) in result.iter_mut().enumerate().take(rows) {
                    let register = first.register.offset(row).ok_or(Fault::Unmeasured)?;
                    let b = self.read(Source { register, ..first })?;
                    *slot = dot(a, b, width);
                }
                self.write(dest, result)
            }
            Instruction::Address(a) => {
                let [x, ..] = self.read(a)?;
                self.address = lane::floor(x);
                Ok(())
            }
        }
    }
}

fn pairwise(a: Value, b: Value, of: fn(f32, f32) -> f32) -> Value {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [of(ax, bx), of(ay, by), of(az, bz), of(aw, bw)]
}

/// 先頭の `width` 成分の内積。左の成分から順に丸めて足す。
fn dot(a: Value, b: Value, width: usize) -> f32 {
    let mut terms = pairwise(a, b, lane::mul).into_iter().take(width);
    let first = terms.next().absent(Absent::PastEnd, 0.0);
    terms.fold(first, lane::add)
}

fn unary(op: Unary, a: Value) -> Value {
    let [x, y, z, w] = a;
    match op {
        Unary::Move => a,
        Unary::Reciprocal => [lane::reciprocal(w); 4],
        Unary::ReciprocalRoot => [lane::reciprocal_root(w); 4],
        Unary::Exponent => [lane::power_of_two(w); 4],
        Unary::Logarithm => [lane::log_two(w); 4],
        Unary::Fraction => [x, y, z, w].map(lane::fraction),
        Unary::Light => {
            let diffuse = if x > 0.0 { x } else { 0.0 };
            let specular = if x > 0.0 && y > 0.0 { lane::lit_power(y, w) } else { 0.0 };
            [1.0, diffuse, specular, 1.0]
        }
        Unary::PartialExponent => {
            let whole = lane::floor(w);
            [lane::power_of_two(whole), lane::fraction(w), lane::partial(lane::power_of_two(w)), 1.0]
        }
        Unary::PartialLogarithm => {
            let (exponent, mantissa) = lane::split(w);
            // 0 の対数は下の桁を落とさない。
            let log = lane::log_two(w);
            [exponent, mantissa, if w == 0.0 { log } else { lane::partial(log) }, 1.0]
        }
    }
}

fn binary(op: Binary, a: Value, b: Value) -> Value {
    match op {
        Binary::Add => pairwise(a, b, lane::add),
        Binary::Multiply => pairwise(a, b, lane::mul),
        Binary::Dot3 => [dot(a, b, 3); 4],
        Binary::Dot4 => [dot(a, b, 4); 4],
        Binary::Minimum => pairwise(a, b, lane::min),
        Binary::Maximum => pairwise(a, b, lane::max),
        Binary::Less => pairwise(a, b, lane::less),
        Binary::NotLess => pairwise(a, b, lane::not_less),
        Binary::Distance => {
            let ([_, ay, az, _], [_, by, _, bw]) = (a, b);
            [1.0, lane::mul(ay, by), az, bw]
        }
    }
}

impl Program {
    /// 版の語で始まるコード `words` を読む。`inputs` は宣言が読む入力の番号の桁の集まり。
    ///
    /// # 契約
    /// - 拒む: 実機が拒むコードなら [`Fault::Invalid`]、測っていない語なら [`Fault::Unmeasured`]
    /// - 後: oPos を書き、宣言した入力だけを読む命令の列 @test(sake_d3d9_core::common::shader::vs::rejects_what_windows_rejects)
    pub fn parse(words: &[u32], inputs: u32) -> Result<Program, Fault> {
        let (version, body) = words.split_first().ok_or(Fault::Invalid)?;
        if !VERSIONS.contains(version) {
            return Err(Fault::Invalid);
        }
        let mut code = Vec::new();
        let mut written = Written::default();
        for (token, operands) in instructions(body)? {
            // def は画素シェーダーだけの命令で、頂点シェーダーに置くと実機は受けない。
            if token == DEF {
                return Err(Fault::Invalid);
            }
            if token & (OPERAND | 0xFFFF_0000) != 0 {
                return Err(Fault::Unmeasured);
            }
            let next = instruction(token, operands, inputs)?;
            written.follow(next)?;
            code.push(next);
        }
        let positioned = code.iter().any(|instruction| instruction.dest().is_some_and(|dest| dest.target == Target::Position));
        if !positioned {
            return Err(Fault::Invalid);
        }
        let program = Program { code };
        let sets = program.written().coordinates.map(|coordinate| coordinate.written != 0);
        // oT0 を書かずに oT1 を書くコードは実機が拒む。他の飛びは測っていない。
        match sets.iter().position(|is_written| !is_written) {
            Some(gap) if sets.iter().skip(gap).any(|&is_written| is_written) => Err(if matches!(sets, [false, true, ..]) { Fault::Invalid } else { Fault::Unmeasured }),
            Some(_) | None => Ok(program),
        }
    }

    /// どの頂点でも同じになる、出力ごとの書く成分。値は持たない。
    ///
    /// # 契約
    /// - 後: 命令の書き先の成分の和 @test(sake::guests d3d8vsout::the_default_host_matches_windows)
    #[must_use]
    pub fn written(&self) -> Outputs {
        let mut machine = Machine { temps: [[0.0; 4]; TEMPS], address: 0.0, inputs: &[[0.0; 4]; INPUTS], constants: &[[0.0; 4]; CONSTANTS], outputs: Outputs::default() };
        for dest in self.code.iter().filter_map(Instruction::dest) {
            if !matches!(dest.target, Target::Temp(_)) {
                // 書き先は読んだときに確かめてある。
                let _kept = machine.write(dest, [0.0; 4]);
            }
        }
        machine.outputs
    }

    /// 一つの頂点の入力と定数から出力を作る。
    ///
    /// # 契約
    /// - 拒む: 定数の外を読むなら [`Fault::Unmeasured`]
    /// - 後: 命令を順に実行した出力 @test(sake_d3d9_core::common::shader::vs::mov_follows_the_mask_swizzle_and_sign)
    pub fn run(&self, inputs: &[Value; INPUTS], constants: &[Value; CONSTANTS]) -> Result<Outputs, Fault> {
        let mut machine = Machine { temps: [[0.0; 4]; TEMPS], address: 0.0, inputs, constants, outputs: Outputs::default() };
        for instruction in &self.code {
            machine.step(*instruction)?;
        }
        Ok(machine.outputs)
    }
}

impl Instruction {
    /// 読む引数と、その計算が使う成分の組。
    fn reads(self) -> Vec<(Source, u8)> {
        const X: u8 = 0b0001;
        const XYZ: u8 = 0b0111;
        const ALL: u8 = 0b1111;
        const W: u8 = 0b1000;
        match self {
            Instruction::Nothing => Vec::new(),
            Instruction::Address(a) => vec![(a, X)],
            Instruction::Unary(op, dest, a) => vec![(
                a,
                match op {
                    Unary::Move | Unary::Fraction => dest.mask.0,
                    Unary::Light => 0b1011,
                    Unary::Reciprocal | Unary::ReciprocalRoot | Unary::Exponent | Unary::Logarithm | Unary::PartialExponent | Unary::PartialLogarithm => W,
                },
            )],
            Instruction::Binary(op, dest, a, b) => {
                let (first, second) = match op {
                    Binary::Dot3 => (XYZ, XYZ),
                    Binary::Dot4 => (ALL, ALL),
                    Binary::Distance => (0b0110, 0b1010),
                    Binary::Add | Binary::Multiply | Binary::Minimum | Binary::Maximum | Binary::Less | Binary::NotLess => (dest.mask.0, dest.mask.0),
                };
                vec![(a, first), (b, second)]
            }
            Instruction::MultiplyAdd(dest, a, b, c) => vec![(a, dest.mask.0), (b, dest.mask.0), (c, dest.mask.0)],
            Instruction::Matrix(shape, _, a, first) => {
                let (width, _) = shape.shape();
                let lanes = if width == 3 { XYZ } else { ALL };
                vec![(a, lanes), (first, lanes)]
            }
        }
    }

    const fn dest(&self) -> Option<Dest> {
        match self {
            Instruction::Unary(_, dest, _) | Instruction::Binary(_, dest, ..) | Instruction::MultiplyAdd(dest, ..) | Instruction::Matrix(_, dest, ..) => Some(*dest),
            Instruction::Nothing | Instruction::Address(_) => None,
        }
    }
}

/// 書き終えた一時レジスターの成分と a0.x。書く前に読むコードを実機は受けない。
#[derive(Default)]
struct Written {
    temps: [u8; TEMPS],
    address: bool,
}

impl Written {
    /// 命令が読む物を確かめ、書く物を覚える。
    fn follow(&mut self, instruction: Instruction) -> Result<(), Fault> {
        for (source, lanes) in instruction.reads() {
            match source.register {
                Register::Temp(index) => {
                    let needed = source.lanes_of(lanes);
                    if self.temps.get(index).is_none_or(|have| needed & !have != 0) {
                        return Err(Fault::Invalid);
                    }
                }
                Register::Relative(_) if !self.address => return Err(Fault::Invalid),
                Register::Relative(_) | Register::Input(_) | Register::Constant(_) => {}
            }
        }
        self.address |= matches!(instruction, Instruction::Address(_));
        if let Some(Dest { target: Target::Temp(index), mask }) = instruction.dest()
            && let Some(have) = self.temps.get_mut(index)
        {
            *have |= mask.0;
        }
        Ok(())
    }
}

impl Source {
    /// 並べ替えの前の成分の組 `lanes` を読むときに使う、レジスターの成分の組。
    fn lanes_of(self, lanes: u8) -> u8 {
        let [x, y, z, w] = self.swizzle;
        let read = |lane: Lane, bit: u8| if lanes & bit == 0 { 0 } else { lane.bit() };
        read(x, 0b0001) | read(y, 0b0010) | read(z, 0b0100) | read(w, 0b1000)
    }
}

/// 命令 `code` と引数の語 `operands` を読む。
fn instruction(code: u32, operands: &[u32], inputs: u32) -> Result<Instruction, Fault> {
    if code == 0 && operands.is_empty() {
        return Ok(Instruction::Nothing);
    }
    // sub は vs_1_x の装置が受けない。
    if code == 3 {
        return Err(Fault::Invalid);
    }
    let (&target, rest) = operands.split_first().ok_or(Fault::Unmeasured)?;
    let mut sources = Vec::with_capacity(rest.len());
    for &word in rest {
        sources.push(source(word, inputs)?);
    }
    one_of_each(&sources)?;
    // mov a0.x。
    if (target >> 28) & 7 == 3 {
        let ([a], 1) = (sources.as_slice(), code) else {
            return Err(Fault::Unmeasured);
        };
        return if target == 0xB001_0000 { Ok(Instruction::Address(*a)) } else { Err(Fault::Unmeasured) };
    }
    let dest = dest(target)?;
    match (code, sources.as_slice()) {
        (19, [a]) => fraction(dest, *a),
        (_, [a]) => {
            let op = match code {
                1 => Unary::Move,
                6 => Unary::Reciprocal,
                7 => Unary::ReciprocalRoot,
                14 => Unary::Exponent,
                15 => Unary::Logarithm,
                16 => Unary::Light,
                78 => Unary::PartialExponent,
                79 => Unary::PartialLogarithm,
                _ => return Err(Fault::Unmeasured),
            };
            Ok(Instruction::Unary(op, dest, *a))
        }
        (20, [a, b]) => matrix(Matrix::By4x4, dest, *a, *b),
        (21, [a, b]) => matrix(Matrix::By4x3, dest, *a, *b),
        (22, [a, b]) => matrix(Matrix::By3x4, dest, *a, *b),
        (23, [a, b]) => matrix(Matrix::By3x3, dest, *a, *b),
        (24, [a, b]) => matrix(Matrix::By3x2, dest, *a, *b),
        (_, [a, b]) => {
            let op = match code {
                2 => Binary::Add,
                5 => Binary::Multiply,
                8 => Binary::Dot3,
                9 => Binary::Dot4,
                10 => Binary::Minimum,
                11 => Binary::Maximum,
                12 => Binary::Less,
                13 => Binary::NotLess,
                17 => Binary::Distance,
                _ => return Err(Fault::Unmeasured),
            };
            Ok(Instruction::Binary(op, dest, *a, *b))
        }
        (4, [a, b, c]) => Ok(Instruction::MultiplyAdd(dest, *a, *b, *c)),
        _ => Err(Fault::Unmeasured),
    }
}

/// frc は y と xy だけを測った。xyzw は実機が拒む。
const fn fraction(dest: Dest, a: Source) -> Result<Instruction, Fault> {
    match dest.mask.0 {
        0x2 | 0x3 => Ok(Instruction::Unary(Unary::Fraction, dest, a)),
        0xF => Err(Fault::Invalid),
        _ => Err(Fault::Unmeasured),
    }
}

/// 行列の掛け算。二つ目の引数は定数で、書く成分は行の数に合わせる。
fn matrix(shape: Matrix, dest: Dest, a: Source, b: Source) -> Result<Instruction, Fault> {
    let (_, rows) = shape.shape();
    let constant = matches!(b.register, Register::Constant(_) | Register::Relative(_));
    let lanes = (0..rows).fold(0_u8, |lanes, _| lanes << 1 | 1);
    if constant && dest.mask.0 == lanes { Ok(Instruction::Matrix(shape, dest, a, b)) } else { Err(Fault::Unmeasured) }
}

/// 一つの命令が読める入力のレジスターと定数のレジスターは、それぞれ一つ。
fn one_of_each(sources: &[Source]) -> Result<(), Fault> {
    let (mut input, mut constant) = (None, None);
    for source in sources {
        let (seen, register) = match source.register {
            Register::Input(index) => (&mut input, (false, index)),
            Register::Constant(index) => (&mut constant, (false, index)),
            Register::Relative(index) => (&mut constant, (true, index)),
            Register::Temp(_) => continue,
        };
        if seen.replace(register).is_some_and(|other| other != register) {
            return Err(Fault::Invalid);
        }
    }
    Ok(())
}

/// レジスターの番号。
fn number(word: u32) -> Result<usize, Fault> {
    usize::try_from(word & 0x7FF).map_err(|_| Fault::Invalid)
}

fn source(word: u32, inputs: u32) -> Result<Source, Fault> {
    let index = number(word)?;
    let relative = word & 0x2000 != 0;
    let register = match ((word >> 28) & 7, relative) {
        (0, false) if index < TEMPS => Register::Temp(index),
        (1, false) if index < INPUTS => {
            if inputs.checked_shr(word & 0x7FF).absent(Absent::OutOfRange, 0) & 1 == 0 {
                return Err(Fault::Invalid);
            }
            Register::Input(index)
        }
        (2, false) if index < CONSTANTS => Register::Constant(index),
        (2, true) => Register::Relative(index),
        // a0 と出力のレジスターは読めない。
        (3..=6, false) => return Err(Fault::Invalid),
        _ => return Err(Fault::Unmeasured),
    };
    let negate = match (word >> 24) & 0xF {
        0 => false,
        1 => true,
        _ => return Err(Fault::Unmeasured),
    };
    let swizzle = [16, 18, 20, 22].map(|shift| Lane::of(word >> shift));
    Ok(Source { register, swizzle, negate })
}

fn dest(word: u32) -> Result<Dest, Fault> {
    let index = number(word)?;
    let mask = Mask(u8::try_from((word >> 16) & 0xF).map_err(|_| Fault::Invalid)?);
    // 書き先の修飾 (飽和や倍率) と相対の書き先は vs_1_x に無い。
    if word & 0x0FF0_E000 != 0 || mask.0 == 0 {
        return Err(Fault::Unmeasured);
    }
    let target = match ((word >> 28) & 7, index) {
        (0, index) if index < TEMPS => Target::Temp(index),
        // 定数と入力には書けない。
        (1 | 2, _) => return Err(Fault::Invalid),
        (4, 0) => Target::Position,
        (4, 1) => Target::Fog,
        (4, 2) => Target::PointSize,
        (5, index) if index < COLORS => Target::Color(index),
        (6, index) if index < COORDINATES => Target::Coordinate(index),
        _ => return Err(Fault::Unmeasured),
    };
    Ok(Dest { target, mask })
}
