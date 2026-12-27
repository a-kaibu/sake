//! 頂点ごとの実行。

use super::*;

/// レジスターの集まり。
pub(super) struct Machine<'a> {
    pub(super) temps: [Value; TEMPS],
    pub(super) address: f32,
    pub(super) inputs: &'a [Value; INPUTS],
    pub(super) constants: &'a [Value; CONSTANTS],
    pub(super) outputs: Outputs,
}

impl Machine<'_> {
    pub(super) fn read(&self, source: Source) -> Result<Value, Fault> {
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

    pub(super) fn write(&mut self, dest: Dest, value: Value) -> Result<(), Fault> {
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

    pub(super) fn step(&mut self, instruction: Instruction) -> Result<(), Fault> {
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

pub(super) fn pairwise(a: Value, b: Value, of: fn(f32, f32) -> f32) -> Value {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [of(ax, bx), of(ay, by), of(az, bz), of(aw, bw)]
}

/// 先頭の `width` 成分の内積。左の成分から順に丸めて足す。
pub(super) fn dot(a: Value, b: Value, width: usize) -> f32 {
    let mut terms = pairwise(a, b, lane::mul).into_iter().take(width);
    let first = terms.next().absent(Absent::PastEnd, 0.0);
    terms.fold(first, lane::add)
}

pub(super) fn unary(op: Unary, a: Value) -> Value {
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

pub(super) fn binary(op: Binary, a: Value, b: Value) -> Value {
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
    pub(super) fn reads(self) -> Vec<(Source, u8)> {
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

    pub(super) const fn dest(&self) -> Option<Dest> {
        match self {
            Instruction::Unary(_, dest, _) | Instruction::Binary(_, dest, ..) | Instruction::MultiplyAdd(dest, ..) | Instruction::Matrix(_, dest, ..) => Some(*dest),
            Instruction::Nothing | Instruction::Address(_) => None,
        }
    }
}

/// 書き終えた一時レジスターの成分と a0.x。書く前に読むコードを実機は受けない。
#[derive(Default)]
pub(super) struct Written {
    pub(super) temps: [u8; TEMPS],
    pub(super) address: bool,
}

impl Written {
    /// 命令が読む物を確かめ、書く物を覚える。
    pub(super) fn follow(&mut self, instruction: Instruction) -> Result<(), Fault> {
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
    pub(super) fn lanes_of(self, lanes: u8) -> u8 {
        let [x, y, z, w] = self.swizzle;
        let read = |lane: Lane, bit: u8| if lanes & bit == 0 { 0 } else { lane.bit() };
        read(x, 0b0001) | read(y, 0b0010) | read(z, 0b0100) | read(w, 0b1000)
    }
}
