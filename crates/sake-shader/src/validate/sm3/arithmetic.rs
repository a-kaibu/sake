//! vs_3_0 の計算の命令。

use super::*;
use super::operand::{Operand, ports, sources};
use super::super::registers::Target;
use super::predicate::{Head, head_words, predicate_write};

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
pub(super) enum Reading {
    /// 書く成分と同じ位置。
    Same,
    /// 一つの成分を並べた元。
    Scalar,
    /// 全ての成分。
    All,
}

/// 命令の形。
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub(super) sources: usize,
    pub(super) reading: Reading,
}

/// 命令 `opcode` の形。
///
/// # 契約
/// - 拒む: 規則を持たない命令なら `None`
/// - 後: 元の数と読み方 @test(sake::guests d3d9sm3::the_default_host_matches_windows)
pub(super) const fn shape(opcode: u32) -> Option<Shape> {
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

impl Shader3 {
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
        let (&word, rest) = operands.split_first()?;
        let Head { target, predicate, indexed, token, rest } = head_words(head, word, rest)?;
        let found = sources(rest, shape.sources)?;
        let file = target.register.file;
        if (opcode == SINCOS && target.mask > 3) || (target.saturate && !matches!(file, File::Temp | File::Texcoord)) || (opcode == MOVA && file != File::Address) {
            return None;
        }
        let mut rules = vec![ports(self.stage, &found)?, shared(self.stage, opcode, target, &found)?, shaped(self.stage, opcode, target), modified(token)];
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
            let places = match (shape.reading, found.get(1)) {
                (Reading::Same, _) => target.mask,
                // texldl の座標は、標本の種類の成分と w を読む。
                (_, Some(sampler)) if opcode == TEXLDL && at == 0 => self.samplers.coordinate(sampler.register.index, true).absent(Absent::Unset, 15),
                _ => 15,
            };
            rules.push(if sampled { self.sampled(source)? } else { self.reads(opcode, source, places)? });
        }
        rules.push(scalars(self.stage, opcode, shape.reading, &found)?);
        rules.push(match opcode {
            SETP => predicate_write(self.stage, word),
            _ if indexed => (target.register.file == File::Texcoord && opcode == MOV).then(Vec::new)?,
            _ => self.write(opcode, target, &found)?,
        });
        (!self.doubtful || rules.iter().all(Vec::is_empty)).then_some(rules)
    }
}

/// 一つの成分を読む命令の元の決まり。
///
/// # 契約
/// - 拒む: rcp・rsq・exp・pow の外の命令が破れば `None`
/// - 後: それらの元が一つの成分を並べたのでなければその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
pub(super) fn scalars(stage: Stage, opcode: u32, reading: Reading, sources: &[Operand]) -> Option<Vec<Fault>> {
    if reading != Reading::Scalar || sources.iter().all(Operand::replicated) {
        return Some(Vec::new());
    }
    let name = match opcode {
        RCP => "rcp",
        RSQ => "rsq",
        EXP => "exp",
        POW => "pow",
        // log は ps_3_0 で測っている。
        0x0F if stage == Stage::Pixel => "log",
        _ => return None,
    };
    Some(vec![Fault::new(stage.pick(0x31B, 0x319), format!("{name} requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)"))])
}

/// 幾つかの枠を使う命令が、書く先と元に同じレジスタを使えない決まり。
///
/// # 契約
/// - 拒む: 同じレジスタでよいか測っていない元が書く先と同じなら `None`
/// - 後: 報告の文の挙げる元が書く先と同じならその誤り @test(sake::guests d3d9sm3::the_default_host_matches_windows)
pub(super) fn shared(stage: Stage, opcode: u32, target: Target, sources: &[Operand]) -> Option<Vec<Fault>> {
    // 挙げる元、挙げないが同じでよい元 (pow_first_same・lrp_second_same)、番号と文。
    let (named, free, id, text): (&[usize], &[usize], u32, &str) = match opcode {
        POW => (&[1], &[0], stage.pick(0x315, 0x2FC), "Dest register for POW cannot be the same as second source register."),
        CRS => (&[0, 1], &[], stage.pick(0x312, 0x2F9), "Dest register for CRS cannot be the same as a source register."),
        M4X4..=M3X2 => (&[0], &[], stage.pick(0x328, 0x3F7), "Dest register cannot be the same as first source register for m*x* instructions."),
        LRP => (&[0, 2], &[1], stage.pick(0x316, 0x2FE), "Dest register for LRP cannot be the same as first or third source register."),
        NRM => (&[0], &[], stage.pick(0x30F, 0x25C), "Src and dest registers for NRM cannot be the same."),
        SINCOS => (&[0], &[], stage.pick(0x300, 0x2FF), "Dest register for SINCOS cannot be the same as first source register."),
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
pub(super) fn shaped(stage: Stage, opcode: u32, target: Target) -> Vec<Fault> {
    let (needed, name, written) = match opcode {
        0x14 => (15, "M4x4", ".xyzw (same as not specifying mask)"),
        0x15 => (7, "M4x3", ".xyz"),
        0x16 => (15, "M3x4", ".xyzw (same as not specifying mask)"),
        0x17 => (7, "M3x3", ".xyz"),
        M3X2 => (3, "M3x2", ".xy"),
        NRM if stage == Stage::Vertex && target.register.file != File::Temp => return vec![Fault::new(0x317, "Dest register type for NRM must be temp (r#).".to_owned())],
        NRM if target.mask != 7 && target.mask != 15 => {
            return vec![Fault::new(stage.pick(0x310, 0x212), "Dest writemask for NRM must be .xyzw (default) or .xyz (or equivalent rgba notation)".to_owned())];
        }
        SINCOS if stage == Stage::Pixel && target.mask > 3 => return vec![Fault::new(0x244, "Dest writemask for SINCOS must be .xy, .x or .y.".to_owned())],
        SINCOS if target.register.file != File::Temp => return only_temp(stage, opcode),
        CRS | POW | LRP if stage == Stage::Vertex && target.register.file != File::Temp => return only_temp(stage, opcode),
        _ => return Vec::new(),
    };
    if target.mask == needed {
        return Vec::new();
    }
    vec![Fault::new(stage.pick(0x327, 0x3F6), format!("{name} instruction must use destination writemask: {written}"))]
}

/// 一時レジスタにしか書けない命令 `opcode` が、他の先へ書いた誤り。
fn only_temp(stage: Stage, opcode: u32) -> Vec<Fault> {
    let (id, text) = match opcode {
        CRS => (0x311, "Dest register type for CRS must be temp (r#)."),
        POW => (0x318, "Dest register type for POW must be temp (r#)."),
        LRP => (0x31C, "Dest register type for LRP must be temp (r#)."),
        _ => (stage.pick(0x434, 0x433), "Dest for SINCOS must be a temp (r#) register."),
    };
    vec![Fault::new(id, text.to_owned())]
}
