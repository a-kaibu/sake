//! 語の列を命令の列に読む。

use super::*;

/// 命令 `code` と引数の語 `operands` を読む。
pub(super) fn instruction(code: u32, operands: &[u32], inputs: u32) -> Result<Instruction, Fault> {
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
pub(super) const fn fraction(dest: Dest, a: Source) -> Result<Instruction, Fault> {
    match dest.mask.0 {
        0x2 | 0x3 => Ok(Instruction::Unary(Unary::Fraction, dest, a)),
        0xF => Err(Fault::Invalid),
        _ => Err(Fault::Unmeasured),
    }
}

/// 行列の掛け算。二つ目の引数は定数で、書く成分は行の数に合わせる。
pub(super) fn matrix(shape: Matrix, dest: Dest, a: Source, b: Source) -> Result<Instruction, Fault> {
    let (_, rows) = shape.shape();
    let constant = matches!(b.register, Register::Constant(_) | Register::Relative(_));
    let lanes = (0..rows).fold(0_u8, |lanes, _| lanes << 1 | 1);
    if constant && dest.mask.0 == lanes { Ok(Instruction::Matrix(shape, dest, a, b)) } else { Err(Fault::Unmeasured) }
}

/// 一つの命令が読める入力のレジスターと定数のレジスターは、それぞれ一つ。
pub(super) fn one_of_each(sources: &[Source]) -> Result<(), Fault> {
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
pub(super) fn number(word: u32) -> Result<usize, Fault> {
    usize::try_from(word & 0x7FF).map_err(|_| Fault::Invalid)
}

pub(super) fn source(word: u32, inputs: u32) -> Result<Source, Fault> {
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

pub(super) fn dest(word: u32) -> Result<Dest, Fault> {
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
