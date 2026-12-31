//! vs_3_0 の計算の命令。

use super::*;
use super::operand::{Operand, sources};
use super::super::registers::{Target, plural};
use super::flow::COUNTER;

/// setp の書く先の語 `word`。p0 でなければ書く先の誤りを [`predicate_write`] が返すので、ここでは形だけを読む。
///
/// # 契約
/// - 拒む: p0 でも一時レジスタでもなければ `None`
/// - 後: 書く先 @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
fn predicate_target(word: u32) -> Option<Target> {
    let mask = word >> 16 & 0xF;
    if word & 0xFFF0_FFFF == PREDICATE && mask != 0 {
        return Some(Target { register: Register { file: File::Temp, index: u32::MAX }, mask, saturate: false });
    }
    Target::from_word(word).filter(|target| target.register.file == File::Temp && !target.saturate)
}

/// setp の書く先の誤り。
fn predicate_write(word: u32) -> Vec<Fault> {
    if word & 0xFFF0_FFFF == PREDICATE {
        return Vec::new();
    }
    vec![Fault::new(0x2D0, "The setp instruction must write to the predicate register.".to_owned())]
}

/// 命令の述語の語 `word` の誤り。
///
/// # 契約
/// - 拒む: p0 でないか、そのままか ! の外の修飾なら `None`
/// - 後: 入れ替えが一つの成分でも .xyzw でもなければその誤り @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
fn predicated(word: u32) -> Option<Vec<Fault>> {
    if word & 0xF000_FFFF != PREDICATE || !matches!(word >> 24 & 0xF, 0 | 13) {
        return None;
    }
    if matches!(word >> 16 & 0xFF, 0x00 | 0x55 | 0xAA | 0xFF | 0xE4) {
        return Some(Vec::new());
    }
    Some(vec![Fault::new(0x2A5, "Source predicate p0 must use one of the following swizzles: .x | .y | .z | .w | .xyzw (same as swizzle not present)".to_owned())])
}

/// p0 の語 (入れ替えと修飾を除く)。
const PREDICATE: u32 = 0xB000_1000;
/// 書く先を a0 にする mova。
const MOVA: u32 = 0x2E;
/// 標本化 texldl。
const TEXLDL: u32 = 0x5F;
/// 逆数 rcp。
const RCP: u32 = 0x06;
/// 平方根の逆数 rsq。
const RSQ: u32 = 0x07;
/// 指数 exp。
const EXP: u32 = 0x0E;
/// 線形補間 lrp。
const LRP: u32 = 0x12;
/// 行列の積 m4x4。
const M4X4: u32 = 0x14;
/// 行列の積 m3x2。
const M3X2: u32 = 0x18;
/// 累乗 pow。
const POW: u32 = 0x20;
/// 外積 crs。
const CRS: u32 = 0x21;
/// 正規化 nrm。
const NRM: u32 = 0x24;
/// 正弦と余弦 sincos。
const SINCOS: u32 = 0x25;

/// 元の成分の読み方。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// 書く成分と同じ位置。
    Same,
    /// 一つの成分を並べた元。
    Scalar,
    /// 全ての成分。
    All,
}

/// 命令の形。
#[derive(Clone, Copy)]
struct Shape {
    sources: usize,
    reading: Reading,
}

/// 命令 `opcode` の形。
///
/// # 契約
/// - 拒む: 規則を持たない命令なら `None`
/// - 後: 元の数と読み方 @test(sake::guests d3d9sm3::the_default_host_matches_windows)
const fn shape(opcode: u32) -> Option<Shape> {
    let (sources, reading) = match opcode {
        MOV | 0x13 | 0x23 | MOVA => (1, Reading::Same),
        0x02 | 0x05 | 0x0A..=0x0D | SETP => (2, Reading::Same),
        0x04 | 0x12 => (3, Reading::Same),
        RCP | RSQ | EXP | 0x0F | 0x4E | 0x4F | SINCOS => (1, Reading::Scalar),
        POW => (2, Reading::Scalar),
        0x08 | 0x09 | 0x11 | M4X4..=M3X2 | CRS | TEXLDL => (2, Reading::All),
        0x10 | NRM => (1, Reading::All),
        0x22 => (3, Reading::All),
        _ => return None,
    };
    Some(Shape { sources, reading })
}

impl Vertex3 {
    /// 算術の命令の誤りを、決まりごとに返す。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令か書き方なら `None`
    /// - 後: 決まりごとの誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Vec<Vec<Fault>>>)]
    pub(super) fn arithmetic(&mut self, head: u32, operands: &[u32]) -> Option<Vec<Vec<Fault>>> {
        let opcode = head & 0xFFFF;
        let shape = shape(opcode)?;
        let (&word, mut rest) = operands.split_first()?;
        // o[aL] の書く先は、後に aL の語が続く。
        let indexed = word & 0x2000 != 0;
        let token = if indexed {
            let (&by, left) = rest.split_first()?;
            rest = left;
            (by == COUNTER).then_some(())?;
            word & !0x2000
        } else {
            word
        };
        let (target, predicate) = if opcode == SETP {
            (predicate_target(token)?, None)
        } else {
            (Target::from_word(token).filter(|_| token & 0x0040_0000 == 0)?, None::<Vec<Fault>>)
        };
        let predicate = if head & PREDICATED == 0 {
            predicate
        } else {
            let (&by, left) = rest.split_first()?;
            rest = left;
            Some(predicated(by)?)
        };
        let found = sources(rest, shape.sources)?;
        let file = target.register.file;
        if (opcode == SINCOS && target.mask > 3) || (target.saturate && !matches!(file, File::Temp | File::Texcoord)) || (opcode == MOVA && file != File::Address) {
            return None;
        }
        let mut rules = vec![ports(&found)?, shared(opcode, target, &found)?, shaped(opcode, target), modified(token)];
        rules.extend(predicate);
        let counted = indexed || found.iter().any(|source| source.counted);
        if counted && !self.blocks.counting()? {
            // loop の外の aL は、定数の元だけを測っている (loop_outside3)。
            if indexed || found.iter().any(|source| source.counted && source.register.file != File::Constant) {
                return None;
            }
            rules.push(vec![Fault::new(0x2C3, "aL can only be referenced in the following scenarios: (1) inside a loop/endloop block, or (2) in a subroutine for which in all cases some call below in the stack is in a loop/endloop block. ".to_owned())]);
        }
        for (at, source) in found.iter().enumerate() {
            let sampled = opcode == TEXLDL && at == 1;
            let places = if shape.reading == Reading::Same { target.mask } else { 15 };
            rules.push(if sampled { self.sampled(source)? } else { self.reads(opcode, source, places)? });
        }
        rules.push(scalars(opcode, shape.reading, &found)?);
        rules.push(match opcode {
            SETP => predicate_write(word),
            _ if indexed => (target.register.file == File::Texcoord && opcode == MOV).then(Vec::new)?,
            _ => self.write(opcode, target, &found)?,
        });
        (!self.doubtful || rules.iter().all(Vec::is_empty)).then_some(rules)
    }

    /// 元を読む決まり。
    pub(super) fn reads(&mut self, opcode: u32, source: &Operand, places: u32) -> Option<Vec<Fault>> {
        let index = source.register.index;
        match source.register.file {
            File::Temp if index < 32 => Some(Vec::new()),
            File::Constant => {
                self.wide |= !source.relative && index > 255;
                Some(Vec::new())
            }
            File::Input if index < 16 => {
                let missing = source.components(places) & !self.inputs.mask(index);
                if missing == 0 {
                    return Some(Vec::new());
                }
                let (plural, list) = (plural(missing), starred(NAMES, missing));
                (opcode == MOV).then(|| vec![Fault::new(0x2BF, format!("Attempt to read undeclared component{plural} of input register v{index} (*): {list}. Components of v# registers to be read must be declared by a dcl statement."))])
            }
            File::Temp | File::Input | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean => None,
        }
    }

    /// texldl の標本を読む決まり。
    fn sampled(&self, source: &Operand) -> Option<Vec<Fault>> {
        let index = source.register.index;
        if source.register.file != File::Sampler || source.swizzle != 0xE4 {
            return None;
        }
        if index > 3 {
            let text = format!("Invalid reg num: {index} for second source param. Max allowed for this type is 3.");
            return Some(vec![Fault::new(0x2AB, text.clone()), Fault::new(0x2AF, text)]);
        }
        if self.samplers >> index & 1 == 0 {
            return Some(vec![Fault::new(0x241, format!("Sampler register s{index} has not been declared."))]);
        }
        Some(Vec::new())
    }

    /// 書く先の決まり。
    fn write(&self, opcode: u32, target: Target, sources: &[Operand]) -> Option<Vec<Fault>> {
        let index = target.register.index;
        let range = |most: u32| Some(vec![Fault::new(0x2D1, format!("Invalid dest reg num: {index}. Max allowed for this reg type is {most}."))]);
        match target.register.file {
            File::Temp if index < 32 => Some(Vec::new()),
            File::Temp => range(31),
            File::Address if opcode == MOVA && index == 0 => Some(Vec::new()),
            File::Address if opcode == MOV && index == 0 => Some(vec![Fault::new(0x2C8, "Only the mova instruction is allowed to write to the address register.".to_owned())]),
            File::Raster | File::Color if opcode == MOV => Some(vec![Fault::new(0x2CE, "Invalid reg type for dest param.".to_owned())]),
            File::Texcoord if index > 11 => range(11),
            File::Texcoord if self.sizes >> index & 1 != 0 => {
                let [source] = sources else {
                    return None;
                };
                if opcode != MOV || target.mask != 15 {
                    return None;
                }
                if source.replicated() {
                    return Some(Vec::new());
                }
                Some(vec![Fault::new(0x308, "When writing to scalar output register, mov instruction must use replicate swizzle on source parameter(s), in order to select single component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned())])
            }
            File::Texcoord => {
                let missing = target.mask & !self.outputs.mask(index);
                if missing == 0 {
                    return Some(Vec::new());
                }
                let (plural, list) = (plural(missing), starred(NAMES, missing));
                Some(vec![Fault::new(0x2C0, format!("Attempt to write undeclared component{plural} of output register o{index} (*): {list}. Components of o# registers to be written must be declared by a dcl statement."))])
            }
            File::Address | File::Raster | File::Color | File::Input | File::Constant | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean => None,
        }
    }
}

/// 一つの命令が読む定数と入力の数の決まり。
///
/// # 契約
/// - 拒む: 定数と入力の両方が二つ以上なら `None`
/// - 後: 二つ以上の違う定数か入力を読めばその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
pub(super) fn ports(sources: &[Operand]) -> Option<Vec<Fault>> {
    let distinct = |file: File| {
        let mut seen: Vec<(u32, bool)> = Vec::new();
        for source in sources {
            let named = (source.register.index, source.relative);
            if source.register.file == file && !seen.contains(&named) {
                seen.push(named);
            }
        }
        seen
    };
    let (constants, inputs) = (distinct(File::Constant), distinct(File::Input));
    let mixed = constants.len() > 1 && constants.iter().any(|&(_, relative)| relative);
    let (constants, inputs) = (constants.len(), inputs.len());
    match (constants > 1, inputs > 1) {
        (false, false) => Some(Vec::new()),
        (true, false) => {
            let count = Fault::new(0x2F0, format!("{constants} different constant registers (c#) read by instruction.  Max. different constant registers readable per instruction is 1. "));
            if mixed {
                let together = Fault::new(0x2ED, "Absolute and relative addressing of constant registers cannot be combined in one instruction.".to_owned());
                return Some(vec![together, count]);
            }
            Some(vec![count])
        }
        (false, true) => Some(vec![Fault::new(0x2EF, format!("{inputs} different input registers (v#) read by instruction.  Max. different input registers readable per instruction is 1. "))]),
        (true, true) => None,
    }
}

/// 一つの成分を読む命令の元の決まり。
///
/// # 契約
/// - 拒む: rcp・rsq・exp・pow の外の命令が破れば `None`
/// - 後: それらの元が一つの成分を並べたのでなければその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
fn scalars(opcode: u32, reading: Reading, sources: &[Operand]) -> Option<Vec<Fault>> {
    if reading != Reading::Scalar || sources.iter().all(Operand::replicated) {
        return Some(Vec::new());
    }
    let name = match opcode {
        RCP => "rcp",
        RSQ => "rsq",
        EXP => "exp",
        POW => "pow",
        _ => return None,
    };
    Some(vec![Fault::new(0x31B, format!("{name} requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)"))])
}

/// 幾つかの枠を使う命令が、書く先と元に同じレジスタを使えない決まり。
///
/// # 契約
/// - 拒む: 同じレジスタでよいか測っていない元が書く先と同じなら `None`
/// - 後: 報告の文の挙げる元が書く先と同じならその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
fn shared(opcode: u32, target: Target, sources: &[Operand]) -> Option<Vec<Fault>> {
    // 挙げる元、挙げないが同じでよい元 (pow_first_same・lrp_second_same)、番号と文。
    let (named, free, id, text): (&[usize], &[usize], u32, &str) = match opcode {
        POW => (&[1], &[0], 0x315, "Dest register for POW cannot be the same as second source register."),
        CRS => (&[0, 1], &[], 0x312, "Dest register for CRS cannot be the same as a source register."),
        M4X4..=M3X2 => (&[0], &[], 0x328, "Dest register cannot be the same as first source register for m*x* instructions."),
        LRP => (&[0, 2], &[1], 0x316, "Dest register for LRP cannot be the same as first or third source register."),
        NRM => (&[0], &[], 0x30F, "Src and dest registers for NRM cannot be the same."),
        SINCOS => (&[0], &[], 0x300, "Dest register for SINCOS cannot be the same as first source register."),
        _ => return Some(Vec::new()),
    };
    let mut broken = false;
    for (at, source) in sources.iter().enumerate() {
        if source.register == target.register {
            if named.contains(&at) {
                broken = true;
            } else if !free.contains(&at) {
                return None;
            }
        }
    }
    Some(if broken { vec![Fault::new(id, text.to_owned())] } else { Vec::new() })
}

/// 書く先の修飾の決まり。
///
/// # 契約
/// - 後: 精度を落とす _pp ならその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
fn modified(word: u32) -> Vec<Fault> {
    if word & 0x0020_0000 == 0 {
        return Vec::new();
    }
    vec![Fault::new(0x2D3, "Invalid dst modifier for vertex shader.".to_owned())]
}

/// 行列の積と、一時レジスタにしか書けない命令の、書く先の決まり。
///
/// # 契約
/// - 後: 行列の積が決まった成分の外を書くか、nrm が .xyz でも .xyzw でもない成分へ書くか、nrm・crs・pow・lrp・sincos が一時レジスタでない先へ書けばその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
fn shaped(opcode: u32, target: Target) -> Vec<Fault> {
    let (needed, name, written) = match opcode {
        0x14 => (15, "M4x4", ".xyzw (same as not specifying mask)"),
        0x15 => (7, "M4x3", ".xyz"),
        0x16 => (15, "M3x4", ".xyzw (same as not specifying mask)"),
        0x17 => (7, "M3x3", ".xyz"),
        M3X2 => (3, "M3x2", ".xy"),
        NRM if target.register.file != File::Temp => return vec![Fault::new(0x317, "Dest register type for NRM must be temp (r#).".to_owned())],
        NRM if target.mask != 7 && target.mask != 15 => {
            return vec![Fault::new(0x310, "Dest writemask for NRM must be .xyzw (default) or .xyz (or equivalent rgba notation)".to_owned())];
        }
        CRS | POW | LRP | SINCOS if target.register.file != File::Temp => return only_temp(opcode),
        _ => return Vec::new(),
    };
    if target.mask == needed {
        return Vec::new();
    }
    vec![Fault::new(0x327, format!("{name} instruction must use destination writemask: {written}"))]
}

/// 一時レジスタにしか書けない命令 `opcode` が、他の先へ書いた誤り。
fn only_temp(opcode: u32) -> Vec<Fault> {
    let (id, text) = match opcode {
        CRS => (0x311, "Dest register type for CRS must be temp (r#)."),
        POW => (0x318, "Dest register type for POW must be temp (r#)."),
        LRP => (0x31C, "Dest register type for LRP must be temp (r#)."),
        _ => (0x434, "Dest for SINCOS must be a temp (r#) register."),
    };
    vec![Fault::new(id, text.to_owned())]
}
