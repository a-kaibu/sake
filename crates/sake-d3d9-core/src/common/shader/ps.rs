//! ps_1_1 から ps_1_4 の画素シェーダーを読み、受ける形を確かめて、描画の実行する形にする。
//!
//! 受ける形は実機 (guest/d3d8psvalid.golden) で測ったもの。測っていない語は [`Fault::Unmeasured`]。

#[cfg(test)]
mod tests;

use sake_raster::fixed3d::{CONSTANTS, Fetch, Issue, Lookup, Modifier, Operand, Operation, PixelProgram, Register, SAMPLERS, Scale, Step, TEMPS};

use super::{DEF, Fault, instructions};

/// 読んだ値で次を読む命令の番号と、その版の下の数の下限。
const DEPENDENTS: [(u32, Minor); 13] = [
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

/// ps_1_4 の texld・texcrd の書く r# と読む座標の番号。段と違う番号の座標と、割る値の修飾は測っていない。
fn paired_stage(to: u32, from: u32) -> Result<usize, Fault> {
    let ((0, into), (3, set)) = (named(to), named(from)) else { return Err(Fault::Unmeasured) };
    if into != set || into >= SAMPLERS || from >> 16 & 0xFFF != 0x0E4 {
        return Err(Fault::Unmeasured);
    }
    Ok(into)
}

/// 命令の使う枠の数。
const fn cost(minor: Minor, operation: Operation) -> u32 {
    match (operation, minor) {
        (Operation::Positive(..), Minor::One | Minor::Two | Minor::Three) => 2,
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

    fn fetch(&mut self, minor: Minor, code: u32, operands: &[u32]) -> Result<(), Fault> {
        if !self.program.steps.is_empty() {
            return Err(Fault::Invalid);
        }
        let (fetch, written) = match (minor, code, operands) {
            (Minor::Four, TEX | TEXCOORD, &[to, from]) => {
                let stage = paired_stage(to, from)?;
                let into = Register::Temp(stage);
                if code == TEX {
                    (Fetch::Sample { to: into, stage }, Some((into, ALL)))
                } else if to >> 16 & 0xF == u32::from(RGB) {
                    (Fetch::Copy { to: into, stage }, Some((into, RGB)))
                } else {
                    return Err(Fault::Invalid);
                }
            }
            (_, TEXKILL, &[to]) => {
                let (3, stage) = named(to) else { return Err(Fault::Invalid) };
                if stage >= SAMPLERS || (minor != Minor::Four && stage >= TEXTURES) {
                    return Err(Fault::Invalid);
                }
                (Fetch::Kill { stage }, None)
            }
            (Minor::One | Minor::Two | Minor::Three, TEX | TEXCOORD, &[to]) => {
                let (3, stage) = named(to) else { return Err(Fault::Invalid) };
                if stage >= TEXTURES {
                    return Err(Fault::Invalid);
                }
                let to = Register::Texture(stage);
                let fetch = if code == TEX { Fetch::Sample { to, stage } } else { Fetch::Coordinate { to, stage } };
                (fetch, Some((to, ALL)))
            }
            _ => return Err(Fault::Invalid),
        };
        if self.pad.is_some() {
            return Err(Fault::Unmeasured);
        }
        // ps_1_3 までの t# の命令は、番号の順に一度ずつ。
        if minor != Minor::Four {
            let stage = match fetch {
                Fetch::Sample { stage, .. } | Fetch::Coordinate { stage, .. } | Fetch::Copy { stage, .. } | Fetch::Dependent { stage, .. } | Fetch::Kill { stage } => stage,
            };
            self.order(stage)?;
        }
        if let Some((to, lanes)) = written {
            self.written(to).ok_or(Fault::Invalid)?.lanes |= lanes;
        }
        self.program.fetches.push(fetch);
        Ok(())
    }

    /// ps_1_3 までの t# の命令の番号 `stage` が、前より後か。
    fn order(&mut self, stage: usize) -> Result<(), Fault> {
        if self.last.is_some_and(|last| last >= stage) {
            return Err(Fault::Invalid);
        }
        self.last = Some(stage);
        Ok(())
    }

    /// texbem から texm3x3 までの、先に読んだ t# を使う命令。
    fn dependent(&mut self, minor: Minor, code: u32, operands: &[u32]) -> Result<(), Fault> {
        let least = if code == TEXM3X3 { Minor::Two } else { DEPENDENTS.iter().find(|(known, _)| *known == code).ok_or(Fault::Unmeasured)?.1 };
        if minor == Minor::Four || minor < least || !self.program.steps.is_empty() {
            return Err(Fault::Invalid);
        }
        let (&to, rest) = operands.split_first().ok_or(Fault::Invalid)?;
        let (&from, rest) = rest.split_first().ok_or(Fault::Invalid)?;
        let (3, stage) = named(to) else { return Err(Fault::Invalid) };
        let ((3, read), swizzle) = (named(from), from >> 16 & 0xFF) else { return Err(Fault::Invalid) };
        if stage >= TEXTURES || read >= stage || self.textures.get(read).is_none_or(|held| held.lanes != ALL) {
            return Err(Fault::Invalid);
        }
        let modifier = match from >> 24 & 0xF {
            0 => Modifier::Plain,
            // ps_1_1 は texm3x* だけが _bx2 を受ける。
            4 if minor > Minor::One || matches!(code, 71..=77 | TEXM3X3) => Modifier::Signed,
            4 => return Err(Fault::Invalid),
            _ => return Err(Fault::Unmeasured),
        };
        if swizzle != 0xE4 {
            return Err(Fault::Unmeasured);
        }
        let source = Operand { register: Register::Texture(read), replicate: None, modifier };
        self.order(stage)?;
        let waiting = self.pad.take();
        if PADS.contains(&code) {
            let count = match waiting {
                None => 1,
                Some((held, count, pad)) if held == source && pad == code && code == 73 && count == 1 => 2,
                Some(_) => return Err(Fault::Unmeasured),
            };
            self.pad = Some((source, count, code));
            return Ok(());
        }
        let lookup = match code {
            67 => Lookup::Bump { lit: false },
            68 => Lookup::Bump { lit: true },
            69 => Lookup::AlphaRed,
            70 => Lookup::GreenBlue,
            82 => Lookup::RedGreen,
            83 => Lookup::DotAlong,
            85 => Lookup::Dot,
            72 => Lookup::Rows2,
            74 => Lookup::Rows3,
            86 => Lookup::Product,
            76 => {
                let &[eye] = rest else { return Err(Fault::Invalid) };
                let (2, constant) = named(eye) else { return Err(Fault::Invalid) };
                Lookup::Mirrored(constant)
            }
            77 => Lookup::Viewed,
            _ => return Err(Fault::Unmeasured),
        };
        // 行の命令は、決まった数の pad の後にだけ続く。
        let rows = match lookup {
            Lookup::Rows2 => Some((1, 71)),
            Lookup::Rows3 | Lookup::Product | Lookup::Mirrored(_) | Lookup::Viewed => Some((2, 73)),
            Lookup::Bump { .. } | Lookup::AlphaRed | Lookup::GreenBlue | Lookup::RedGreen | Lookup::DotAlong | Lookup::Dot => None,
        };
        let fits = match (waiting, rows) {
            (None, None) => true,
            (Some((held, count, pad)), Some(needed)) => held == source && (count, pad) == needed,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if !fits || (!matches!(lookup, Lookup::Mirrored(_)) && !rest.is_empty()) {
            return Err(Fault::Unmeasured);
        }
        let to = Register::Texture(stage);
        self.written(to).ok_or(Fault::Invalid)?.lanes = ALL;
        self.program.fetches.push(Fetch::Dependent { to, stage, source, lookup });
        Ok(())
    }

    fn arithmetic(&mut self, minor: Minor, token: u32, operands: &[u32]) -> Result<(), Fault> {
        let (code, paired) = (token & !COISSUE, token & COISSUE != 0);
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
            && (mask != ALL || number >= TEXTURES || !self.program.fetches.iter().any(|fetch| matches!(fetch, Fetch::Sample { to, .. } | Fetch::Coordinate { to, .. } | Fetch::Dependent { to, .. } if *to == held)))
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
        // ps_1_3 まで、並べた二つ目のアルファの cnd は、条件を読まずに二つ目の引数を取る。
        let operation = match operation {
            Operation::Above(_, taken, _) if paired && minor != Minor::Four && mask == ALPHA => Operation::Move(taken),
            Operation::Above(..)
            | Operation::Positive(..)
            | Operation::Move(..)
            | Operation::Add(..)
            | Operation::Subtract(..)
            | Operation::Multiply(..)
            | Operation::MultiplyAdd(..)
            | Operation::Dot3(..)
            | Operation::Dot4(..)
            | Operation::Interpolate(..) => operation,
        };
        let step = Step { operation, to: held, mask, saturate, scale };
        if paired {
            // 並べられるのは、片方が .rgb で他方が .a の二つ。dp4 は並べられず、dp3 は .rgb の側だけ。
            let first = match self.program.steps.last() {
                Some(&Issue { first, second: None }) => first,
                Some(&Issue { second: Some(_), .. }) | None => return Err(Fault::Invalid),
            };
            let apart = matches!((first.mask, step.mask), (RGB, ALPHA) | (ALPHA, RGB));
            let fits = |step: Step| match step.operation {
                Operation::Dot4(..) => false,
                Operation::Dot3(..) => step.mask == RGB,
                Operation::Move(..) | Operation::Add(..) | Operation::Subtract(..) | Operation::Multiply(..) | Operation::MultiplyAdd(..) | Operation::Interpolate(..) | Operation::Above(..) | Operation::Positive(..) => true,
            };
            if !apart || !fits(first) || !fits(step) {
                return Err(Fault::Invalid);
            }
            // 二つ目は、一つ目が書く前の値を読む。
            let after = (std::mem::replace(&mut self.temps, self.before.0), std::mem::replace(&mut self.textures, self.before.1));
            let read = self.check(minor, operation, &sources, mask);
            (self.temps, self.textures) = after;
            read?;
            self.count(minor, cost(minor, operation).saturating_sub(cost(minor, first.operation)), operation)?;
        } else {
            self.before = (self.temps, self.textures);
            self.check(minor, operation, &sources, mask)?;
            self.count(minor, cost(minor, operation), operation)?;
        }
        let written = self.written(held).ok_or(Fault::Invalid)?;
        written.lanes |= mask;
        written.saturated = if saturate { written.saturated | mask } else { written.saturated & !mask };
        match self.program.steps.last_mut() {
            Some(issue) if paired => issue.second = Some(step),
            Some(_) | None => self.program.steps.push(Issue { first: step, second: None }),
        }
        Ok(())
    }

    /// 枠と、演算の数の上限。
    fn count(&mut self, minor: Minor, slots: u32, operation: Operation) -> Result<(), Fault> {
        match operation {
            Operation::Positive(..) if minor != Minor::Four => self.compares = self.compares.saturating_add(1),
            Operation::Dot4(..) => self.dots = self.dots.saturating_add(1),
            Operation::Positive(..)
            | Operation::Move(..)
            | Operation::Add(..)
            | Operation::Subtract(..)
            | Operation::Multiply(..)
            | Operation::MultiplyAdd(..)
            | Operation::Dot3(..)
            | Operation::Interpolate(..)
            | Operation::Above(..) => {}
        }
        self.slots = self.slots.saturating_add(slots);
        if self.slots > SLOTS || self.compares > 3 || (minor != Minor::Four && self.dots > 4) {
            return Err(Fault::Invalid);
        }
        Ok(())
    }

    /// 引数の組み合わせ。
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
            TEX | TEXCOORD | TEXKILL => reader.fetch(minor, token, operands)?,
            67..=74 | 76 | 77 | 82 | 83 | 85 | TEXM3X3 => reader.dependent(minor, token, operands)?,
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
