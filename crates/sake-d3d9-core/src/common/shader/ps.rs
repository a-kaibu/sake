//! ps_1_1 から ps_1_4 の画素シェーダーを読み、受ける形を確かめて、描画の実行する形にする。
//!
//! 受ける形は実機 (guest/d3d8psvalid.golden) で測ったもの。測っていない語は [`Fault::Unmeasured`]。

mod texturing;
mod arithmetic;
mod four;
#[cfg(test)]
mod tests;

use sake_num::Clamped;
use sake_raster::fixed3d::{CONSTANTS, Fetch, Issue, Lookup, Modifier, Operand, Operation, PixelProgram, Register, Scale, Step, TEMPS};

use super::{DEF, Fault, instructions};

/// 読んだ値で次を読む命令の番号と、その版の下の数の下限。
const DEPENDENTS: [(u32, Minor); 14] = [
    (67, Minor::One),
    (68, Minor::One),
    (69, Minor::One),
    (70, Minor::One),
    (71, Minor::One),
    (72, Minor::One),
    (73, Minor::One),
    (74, Minor::One),
    (76, Minor::One),
    (77, Minor::One),
    (82, Minor::Two),
    (83, Minor::Two),
    (TEXM3X2DEPTH, Minor::Three),
    (85, Minor::Two),
];
/// texm3x3 の命令の番号。
const TEXM3X3: u32 = 86;
/// texm3x2pad と texm3x3pad の命令の番号。
const PADS: [u32; 2] = [71, 73];
/// texcoord と texcrd の命令の番号。
const TEXCOORD: u32 = 64;
/// texkill の命令の番号。
const TEXKILL: u32 = 65;
/// tex と texld の命令の番号。
const TEX: u32 = 66;
/// texm3x2depth の命令の番号。ps_1_3 だけ。
const TEXM3X2DEPTH: u32 = 84;
/// bem の命令の番号。
const BEM: u32 = 89;
/// 前の命令と並べて実行する印 (D3DSI_COISSUE)。
const COISSUE: u32 = 0x4000_0000;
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
        // ps_1_4 の演算は t# を読めない。
        (3, _) if minor < Minor::Four => return Err(Fault::Unmeasured),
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

/// 命令の使う枠の数。
const fn cost(minor: Minor, operation: Operation) -> u32 {
    match (operation, minor) {
        (Operation::Positive(..), Minor::One | Minor::Two | Minor::Three) | (Operation::Bump(..), _) => 2,
        (
            Operation::Positive(..)
            | Operation::Move(..)
            | Operation::Add(..)
            | Operation::Subtract(..)
            | Operation::Multiply(..)
            | Operation::MultiplyAdd(..)
            | Operation::Dot3(..)
            | Operation::Dot4(..)
            | Operation::Interpolate(..)
            | Operation::Above(..),
            _,
        ) => 1,
    }
}

/// 読み進めた命令の列の状態。
#[derive(Default)]
struct Reader {
    program: PixelProgram,
    /// 続きの命令を待つ texm3x?pad: 読む引数と、並んだ数と、命令の番号。
    pad: Option<(Operand, u32, u32)>,
    /// 最後のテクスチャの命令の番号。
    last: Option<usize>,
    temps: [Written; TEMPS],
    textures: [Written; TEXTURES],
    /// 最後の命令が書く前の `temps` と `textures`。
    before: ([Written; TEMPS], [Written; TEXTURES]),
    slots: u32,
    compares: u32,
    dots: u32,
}

impl Reader {
    fn written(&mut self, register: Register) -> Option<&mut Written> {
        register.slot(&mut self.temps, &mut self.textures)
    }

    /// `need` の成分を読めるか。
    fn readable(&mut self, minor: Minor, operand: Operand, need: u8) -> Result<(), Fault> {
        let need = match operand.replicate {
            Some(part) => 1_u8.unbounded_shl(u32::clamped(part)),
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
}

/// 版の語から始まるコード `words` を読む。
///
/// # 契約
/// - 拒む: 実機が拒むコードなら [`Fault::Invalid`]、ps_1_x でないか測っていない語なら [`Fault::Unmeasured`]
/// - 後: 実行する形の命令 @test(sake_d3d9_core::common::shader::ps::reading_never_stops) @test(sake::guests d3d8ps::the_default_host_matches_windows)
pub fn parse(words: &[u32]) -> Result<PixelProgram, Fault> {
    let (&version, body) = words.split_first().ok_or(Fault::Invalid)?;
    let minor = Minor::of(version).ok_or(Fault::Unmeasured)?;
    let mut reader = Reader::default();
    if minor == Minor::Four {
        return reader.read_four(&instructions(body)?);
    }
    for (token, operands) in instructions(body)? {
        match token {
            DEF => reader.define(operands)?,
            TEX | TEXCOORD | TEXKILL => reader.fetch(minor, token, operands)?,
            67..=74 | 76 | 77 | 82 | 83 | TEXM3X2DEPTH | 85 | TEXM3X3 => reader.dependent(minor, token, operands)?,
            // テクスチャの命令と def は並べられない。
            _ if matches!(token & !COISSUE, DEF | TEXCOORD | TEXKILL | TEX) => return Err(Fault::Invalid),
            // phase と、他の印は測っていない。
            _ if token & !COISSUE > 0xFFFF => return Err(Fault::Unmeasured),
            token => reader.arithmetic(minor, token, operands)?,
        }
    }
    if reader.pad.is_some() {
        return Err(Fault::Unmeasured);
    }
    if reader.temps.first().is_none_or(|first| first.lanes != ALL) {
        return Err(Fault::Invalid);
    }
    Ok(reader.program)
}
