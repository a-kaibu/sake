//! ps_1_1 から ps_1_4 の画素シェーダーを読み、受ける形を確かめて、描画の実行する形にする。
//!
//! 受ける形は実機 (guest/d3d8psvalid.golden) で測ったもの。測っていない語は [`Fault::Unmeasured`]。

#[cfg(test)]
mod tests;

use sake_raster::fixed3d::{CONSTANTS, Fetch, Modifier, Operand, Operation, PixelProgram, Register, SAMPLERS, Scale, Step, TEMPS};

use super::{DEF, Fault, instructions};

/// tex と texld の命令の番号。
const TEX: u32 = 66;
/// ps_1_1 から ps_1_3 のテクスチャのレジスターの数。
const TEXTURES: usize = 4;
/// 演算の枠の数。
const SLOTS: u32 = 8;
/// 全ての成分。
const ALL: u8 = 0xF;
/// 赤、緑、青。
const RGB: u8 = 0x7;
/// アルファ。
const ALPHA: u8 = 0x8;

/// 版の下の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Minor {
    One,
    Two,
    Three,
    Four,
}

impl Minor {
    const fn of(version: u32) -> Option<Minor> {
        match version {
            0xFFFF_0101 => Some(Minor::One),
            0xFFFF_0102 => Some(Minor::Two),
            0xFFFF_0103 => Some(Minor::Three),
            0xFFFF_0104 => Some(Minor::Four),
            _ => None,
        }
    }
}

/// レジスターの種類と番号。
fn named(token: u32) -> (u32, usize) {
    let kind = token >> 28 & 7 | token >> 8 & 0x18;
    let [low, high, ..] = token.to_le_bytes();
    (kind, usize::from(u16::from_le_bytes([low, high & 7])))
}

/// 読む引数。
fn operand(minor: Minor, token: u32) -> Result<Operand, Fault> {
    let (kind, number) = named(token);
    let register = match (kind, number) {
        (0, number) if number < TEMPS && (minor == Minor::Four || number < 2) => Register::Temp(number),
        (1, number) if number < 2 => Register::Color(number),
        (2, number) if number < CONSTANTS => Register::Constant(number),
        (3, number) if number < TEXTURES && minor < Minor::Four => Register::Texture(number),
        (3, _) => return Err(Fault::Unmeasured),
        _ => return Err(Fault::Invalid),
    };
    let replicate = match (token >> 16 & 0xFF, minor) {
        (0xE4, _) => None,
        (0xFF, _) => Some(3),
        (0xAA, Minor::Four) => Some(2),
        (0x55, Minor::Four) => Some(1),
        (0x00, Minor::Four) => Some(0),
        (0xAA | 0x55 | 0x00, _) => return Err(Fault::Invalid),
        _ => return Err(Fault::Unmeasured),
    };
    let modifier = match (token >> 24 & 0xF, minor) {
        (0, _) => Modifier::Plain,
        (1, _) => Modifier::Negate,
        (2, _) => Modifier::Bias,
        (3, _) => Modifier::NegateBias,
        (4, _) => Modifier::Signed,
        (5, _) => Modifier::NegateSigned,
        (6, _) => Modifier::Complement,
        (7, Minor::Four) => Modifier::Twice,
        (8, Minor::Four) => Modifier::NegateTwice,
        (7 | 8, _) => return Err(Fault::Invalid),
        _ => return Err(Fault::Unmeasured),
    };
    Ok(Operand { register, replicate, modifier })
}

/// 成分ごとの、書いたかと、最後の書き込みが飽和したか。
#[derive(Clone, Copy, Debug, Default)]
struct Written {
    lanes: u8,
    saturated: u8,
}

/// 読み進めた命令の列の状態。
#[derive(Default)]
struct Reader {
    program: PixelProgram,
    temps: [Written; TEMPS],
    textures: [Written; TEXTURES],
    slots: u32,
    compares: u32,
    dots: u32,
}

impl Reader {
    fn written(&mut self, register: Register) -> Option<&mut Written> {
        match register {
            Register::Temp(index) => self.temps.get_mut(index),
            Register::Texture(index) => self.textures.get_mut(index),
            Register::Color(_) | Register::Constant(_) => None,
        }
    }

    /// `need` の成分を読めるか。
    fn readable(&mut self, minor: Minor, operand: Operand, need: u8) -> Result<(), Fault> {
        let need = match operand.replicate {
            Some(part) => u8::try_from(part).map_or(0, |part| 1_u8.unbounded_shl(u32::from(part))),
            None => need,
        };
        let Some(&mut held) = self.written(operand.register) else { return Ok(()) };
        // ps_1_1 は、飽和して書いた値の符号を変えて読めない。
        let negated = minor == Minor::One && matches!(operand.modifier, Modifier::Negate | Modifier::NegateBias);
        if held.lanes & need != need || (negated && held.saturated & need != 0) {
            return Err(Fault::Invalid);
        }
        Ok(())
    }

    fn define(&mut self, operands: &[u32]) -> Result<(), Fault> {
        let &[to, x, y, z, w] = operands else { return Err(Fault::Invalid) };
        let (2, number) = named(to) else { return Err(Fault::Invalid) };
        if number >= CONSTANTS || !self.program.steps.is_empty() {
            return Err(Fault::Invalid);
        }
        self.program.defined.push((number, [x, y, z, w].map(f32::from_bits)));
        Ok(())
    }

    fn fetch(&mut self, minor: Minor, operands: &[u32]) -> Result<(), Fault> {
        let (to, stage) = match (minor, operands) {
            (Minor::Four, &[to, from]) => {
                let ((0, into), (3, set)) = (named(to), named(from)) else { return Err(Fault::Unmeasured) };
                // 段と違う番号の座標と、割る値の修飾は測っていない。
                if into != set || into >= SAMPLERS || from >> 16 & 0xFFF != 0x0E4 {
                    return Err(Fault::Unmeasured);
                }
                (Register::Temp(into), into)
            }
            (Minor::One | Minor::Two | Minor::Three, &[to]) => {
                let (3, into) = named(to) else { return Err(Fault::Invalid) };
                if into >= TEXTURES {
                    return Err(Fault::Invalid);
                }
                (Register::Texture(into), into)
            }
            _ => return Err(Fault::Invalid),
        };
        let ordered = self.program.fetches.last().is_none_or(|last| last.stage < stage);
        if !ordered || !self.program.steps.is_empty() {
            return Err(Fault::Unmeasured);
        }
        self.written(to).ok_or(Fault::Invalid)?.lanes = ALL;
        self.program.fetches.push(Fetch { to, stage });
        Ok(())
    }

    fn arithmetic(&mut self, minor: Minor, code: u32, operands: &[u32]) -> Result<(), Fault> {
        if !matches!(code, 1..=5 | 8 | 9 | 18 | 80 | 88) {
            return Err(Fault::Unmeasured);
        }
        let (&to, sources) = operands.split_first().ok_or(Fault::Invalid)?;
        let sources = sources.iter().map(|&token| operand(minor, token)).collect::<Result<Vec<_>, _>>()?;
        let operation = match (code, sources.as_slice()) {
            (1, &[a]) => Operation::Move(a),
            (2, &[a, b]) => Operation::Add(a, b),
            (3, &[a, b]) => Operation::Subtract(a, b),
            (4, &[a, b, c]) => Operation::MultiplyAdd(a, b, c),
            (5, &[a, b]) => Operation::Multiply(a, b),
            (8, &[a, b]) => Operation::Dot3(a, b),
            (9, &[a, b]) if minor >= Minor::Two => Operation::Dot4(a, b),
            (18, &[a, b, c]) => Operation::Interpolate(a, b, c),
            (80, &[a, b, c]) => Operation::Above(a, b, c),
            (88, &[a, b, c]) if minor >= Minor::Two => Operation::Positive(a, b, c),
            _ => return Err(Fault::Invalid),
        };
        let (kind, number) = named(to);
        let held = match (kind, minor) {
            (0, _) if number < TEMPS && (minor == Minor::Four || number < 2) => Register::Temp(number),
            (3, Minor::One | Minor::Two | Minor::Three) => Register::Texture(number),
            _ => return Err(Fault::Invalid),
        };
        let mask = u8::try_from(to >> 16 & 0xF).or(Err(Fault::Invalid))?;
        let masked = match minor {
            Minor::Four => mask != 0,
            Minor::One | Minor::Two | Minor::Three => matches!(mask, ALL | RGB | ALPHA),
        };
        if !masked || (matches!(operation, Operation::Dot3(..)) && minor != Minor::Four && mask == ALPHA) {
            return Err(Fault::Invalid);
        }
        // t# への書き込みは、tex で読んだ t# の全ての成分への物だけを測った。
        if let Register::Texture(number) = held
            && (mask != ALL || !self.program.fetches.iter().any(|fetch| fetch.stage == number))
        {
            return Err(Fault::Unmeasured);
        }
        let saturate = match to >> 20 & 0xF {
            0 => false,
            1 => true,
            _ => return Err(Fault::Invalid),
        };
        let scale = match (to >> 24 & 0xF, minor) {
            (0, _) => Scale::One,
            (1, _) => Scale::Twice,
            (2, _) => Scale::Four,
            (15, _) => Scale::Half,
            (3, Minor::Four) => Scale::Eight,
            (14, Minor::Four) => Scale::Quarter,
            (13, Minor::Four) => Scale::Eighth,
            _ => return Err(Fault::Invalid),
        };
        self.check(minor, operation, &sources, mask)?;
        let written = self.written(held).ok_or(Fault::Invalid)?;
        written.lanes |= mask;
        written.saturated = if saturate { written.saturated | mask } else { written.saturated & !mask };
        self.program.steps.push(Step { operation, to: held, mask, saturate, scale });
        Ok(())
    }

    /// 引数の組み合わせと、命令の数の上限。
    fn check(&mut self, minor: Minor, operation: Operation, sources: &[Operand], mask: u8) -> Result<(), Fault> {
        let mut constants = 0_u8;
        for source in sources {
            if let Register::Constant(index) = source.register {
                constants |= u8::try_from(index).map_or(0, |index| 1_u8.unbounded_shl(u32::from(index)));
            }
            let need = match operation {
                Operation::Dot3(..) => RGB,
                Operation::Dot4(..) => ALL,
                Operation::Move(..) | Operation::Add(..) | Operation::Subtract(..) | Operation::Multiply(..) | Operation::MultiplyAdd(..) | Operation::Interpolate(..) | Operation::Above(..) | Operation::Positive(..) => mask,
            };
            self.readable(minor, *source, need)?;
        }
        if constants.count_ones() > 2 {
            return Err(Fault::Invalid);
        }
        let refused = minor != Minor::Four
            && match operation {
                Operation::Interpolate(share, ..) => !matches!(share.modifier, Modifier::Plain | Modifier::Complement),
                Operation::Above(test, ..) => test != (Operand { register: Register::Temp(0), replicate: Some(3), modifier: Modifier::Plain }),
                Operation::Move(..) | Operation::Add(..) | Operation::Subtract(..) | Operation::Multiply(..) | Operation::MultiplyAdd(..) | Operation::Dot3(..) | Operation::Dot4(..) | Operation::Positive(..) => false,
            };
        if refused {
            return Err(Fault::Invalid);
        }
        let cost = match operation {
            Operation::Positive(..) if minor != Minor::Four => {
                self.compares = self.compares.saturating_add(1);
                2
            }
            Operation::Dot4(..) => {
                self.dots = self.dots.saturating_add(1);
                1
            }
            Operation::Positive(..)
            | Operation::Move(..)
            | Operation::Add(..)
            | Operation::Subtract(..)
            | Operation::Multiply(..)
            | Operation::MultiplyAdd(..)
            | Operation::Dot3(..)
            | Operation::Interpolate(..)
            | Operation::Above(..) => 1,
        };
        self.slots = self.slots.saturating_add(cost);
        if self.slots > SLOTS || self.compares > 3 || (minor != Minor::Four && self.dots > 4) {
            return Err(Fault::Invalid);
        }
        Ok(())
    }
}

/// 版の語から始まるコード `words` を読む。
///
/// # 契約
/// - 拒む: 実機が拒むコードなら [`Fault::Invalid`]、ps_1_x でないか測っていない語なら [`Fault::Unmeasured`]
/// - 後: 実行する形の命令 @test(sake_d3d9_core::common::shader::ps::reading_never_stops) @test(sake::guests d3d8ps::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの語の列でも (収まらなければ拒む)
pub fn parse(words: &[u32]) -> Result<PixelProgram, Fault> {
    let (&version, body) = words.split_first().ok_or(Fault::Invalid)?;
    let minor = Minor::of(version).ok_or(Fault::Unmeasured)?;
    let mut reader = Reader::default();
    for (token, operands) in instructions(body)? {
        match token {
            DEF => reader.define(operands)?,
            TEX => reader.fetch(minor, operands)?,
            // 並べて実行する印と phase は測っていない。
            _ if token > 0xFFFF => return Err(Fault::Unmeasured),
            code => reader.arithmetic(minor, code, operands)?,
        }
    }
    if reader.temps.first().is_none_or(|first| first.lanes != ALL) {
        return Err(Fault::Invalid);
    }
    Ok(reader.program)
}
