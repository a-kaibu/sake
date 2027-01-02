//! ps_3_0 の計算と標本の命令 (Windows 実機 guest/d3d9ps3.golden)。

use super::*;
use super::operand::{Operand, ports};
use super::predicate::{predicated, predicate_target};
use super::super::Place;
use super::super::registers::Target;

/// texkill。
const TEXKILL: u32 = 0x41;
/// texld (投影と偏りを含む)。
pub(super) const TEXLD: u32 = 0x42;
/// cmp。
const CMP: u32 = 0x58;

/// r# を元にすると勾配を使う命令。
const fn gradient(opcode: u32) -> bool {
    matches!(opcode, TEXLD | 0x5B | 0x5C)
}

/// ピクセルの元の語。
pub(super) struct Reading {
    pub(super) operand: Operand,
    /// 元の修飾。
    pub(super) modifier: u32,
}

/// ピクセルの元の語を全て読む。v# の相対の番地には aL、c# には aL の語が続く。
fn words(mut rest: &[u32]) -> Option<Vec<Reading>> {
    let mut found = Vec::new();
    while let Some((&word, left)) = rest.split_first() {
        rest = left;
        let modifier = word >> 24 & 0xF;
        if word & 0x8000_C000 != 0x8000_0000 {
            return None;
        }
        let mut operand = Operand { register: Register::from_word(word)?, swizzle: word >> 16 & 0xFF, relative: word & 0x2000 != 0, counted: false };
        if operand.relative {
            let (&by, left) = rest.split_first()?;
            rest = left;
            operand.counted = by == super::flow::COUNTER;
            if !operand.counted {
                return None;
            }
        }
        found.push(Reading { operand, modifier });
    }
    Some(found)
}

/// 元の型が読めないもの (oC・oDepth・aL) だけの語の並びか。
const fn unreadable(rest: &[u32]) -> bool {
    matches!(rest, [word] if matches!(*word >> 28 & 7 | *word >> 8 & 0x18, 8 | 9 | 15))
}

impl Shader3 {
    /// 計算と標本の命令を検査して覚える。
    ///
    /// # 契約
    /// - 後: 合えば空の `Go`、測った誤りなら報告、他は `Unmeasured` @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn compute(&mut self, head: u32, operands: &[u32]) -> Step {
        // oC[aL] へは書けず、そこで検査をやめる (relative_output)。
        if head & 0xFFFF == MOV && operands.first().is_some_and(|word| word & 0x2000 != 0) {
            let mut fault = Fault::new(0x003, "Reserved bit(s) set in destination parameter token!  Aborting validation.".to_owned());
            fault.place = Place::Word;
            return Step::Stop(fault);
        }
        let rules = self.pixel_rules(head, operands).map(Step::gather);
        rules.absent(Absent::Declined, Step::Unmeasured)
    }

    fn pixel_rules(&mut self, head: u32, operands: &[u32]) -> Option<Vec<Vec<Fault>>> {
        let opcode = head & 0xFFFF;
        let (&word, mut rest) = operands.split_first()?;
        let mut rules = Vec::new();
        let predicate = head & PREDICATED != 0;
        if predicate {
            let (&by, left) = rest.split_first()?;
            rest = left;
            rules.push(predicated(self.stage, by)?);
        }
        if opcode == TEXKILL {
            rules.push(killed(word, rest)?);
            return Some(rules);
        }
        let shape = arithmetic::shape(opcode).or_else(|| sampling(opcode))?;
        // _centroid は入力の宣言だけの修飾。
        if word & 0x0040_0000 != 0 {
            rules.push(vec![Fault::new(0x245, "_centroid flag only permitted on dcl v# statements.".to_owned())]);
        }
        let token = word & !0x0040_0000;
        let target = if opcode == SETP { predicate_target(token)? } else { Target::from_word(token)? };
        if unreadable(rest) && opcode == MOV {
            rules.push(vec![Fault::new(0x2A7, "Invalid reg type for first source param.".to_owned())]);
            return Some(rules);
        }
        let found = words(rest)?;
        if found.len() != shape.sources {
            return None;
        }
        let held: Vec<Operand> = found.iter().map(|reading| reading.operand).collect();
        // 入れ替えた vFace の誤りには、定数の数の誤りが続く (vface)。
        let mut counted = ports(self.stage, &held)?;
        if !held.iter().any(|source| source.register.file == File::Misc && source.register.index == 1 && source.swizzle != 0xE4) {
            rules.push(std::mem::take(&mut counted));
        }
        rules.push(arithmetic::shared(self.stage, opcode, target, &held)?);
        rules.push(arithmetic::shaped(self.stage, opcode, target));
        for (at, reading) in found.iter().enumerate() {
            let places = if shape.reading == arithmetic::Reading::Same { target.mask } else { 15 };
            let mut read = match at {
                1 if matches!(opcode, TEXLD | 0x5D | 0x5F) => self.sampler(reading)?,
                _ if matches!(opcode, TEXLD | 0x5D | 0x5F) => self.sample_source(head, at, reading, held.get(1)?.register.index)?,
                _ => self.source(opcode, at, reading, places)?,
            };
            if !read.is_empty() && reading.operand.register.file == File::Misc {
                read.append(&mut counted);
            }
            rules.push(read);
        }
        rules.push(arithmetic::scalars(self.stage, opcode, shape.reading, &held)?);
        if opcode == 0x5A && held.get(2).is_some_and(|third| !third.replicated()) {
            rules.push(vec![Fault::new(0x3C1, "Third source parameter for dp2add must use a replicate swizzle (.r, .g, .b, .a) to select a scalar component.".to_owned())]);
        }
        if gradient(opcode) && held.first().is_some_and(|first| first.register.file == File::Temp) && self.blocks.gradient(predicate) {
            rules.push(vec![dependent()]);
        }
        rules.push(if opcode == SETP { predicate::predicate_write(self.stage, word) } else { pixel_write(opcode, target, &held)? });
        (!self.doubtful || rules.iter().all(Vec::is_empty)).then_some(rules)
    }

    /// `at` 番目の元を読む決まり。
    pub(super) fn source(&self, opcode: u32, at: usize, reading: &Reading, places: u32) -> Option<Vec<Fault>> {
        let Reading { operand, modifier } = reading;
        let index = operand.register.index;
        if opcode == TEXLD && *modifier != 0 {
            return Some(vec![Fault::new(0x231, "(first source param) Negate or abs modifiers not permitted on source parameters to texld*".to_owned())]);
        }
        if !matches!(modifier, 0 | 1 | 11 | 12) {
            return None;
        }
        match operand.register.file {
            File::Temp if index < 32 => Some(Vec::new()),
            File::Constant if operand.relative => Some(vec![Fault::new(0x16D, "Relative addressing only permitted on input (v#) registers (first source param).".to_owned())]),
            File::Constant if index < 224 => Some(Vec::new()),
            File::Constant if at == 0 => Some(self.stage.out_of_range(index, "first", 223)),
            File::Input if operand.counted => self.counted_input(),
            File::Input if index < 10 => {
                let missing = operand.components(places) & !self.inputs.mask(index);
                if missing == 0 {
                    return Some(Vec::new());
                }
                (!missing.is_power_of_two()).then(|| vec![Fault::new(0x3D8, format!("Components of register v{index} being read, but not declared. v# registers must be declared using dcl statement(s) (down to the component level). Affected components (*): {}", starred(NAMES_COLOR, missing)))])
            }
            File::Input if at == 0 => Some(self.stage.out_of_range(index, "first", 9)),
            File::Misc if index == 0 => self.position(operand.components(places)),
            File::Misc if index == 1 => Some(self.face(opcode, at, operand.swizzle)),
            File::Temp | File::Constant | File::Input | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => None,
        }
    }

    /// v[aL] を読む決まり。
    fn counted_input(&self) -> Option<Vec<Fault>> {
        if self.blocks.counting()? {
            return Some(Vec::new());
        }
        Some(vec![Fault::new(0x172, "aL can only be referenced in the following scenarios: (1) inside a loop/endloop block, or (2) in a subroutine for which in all cases some call below in the stack is in a loop/endloop block. ".to_owned())])
    }

    /// vPos の成分 `read` を読む決まり。
    fn position(&self, read: u32) -> Option<Vec<Fault>> {
        if self.vpos == 0 {
            return Some(vec![Fault::new(0x3D9, format!("Component(s) of register vPos being read, but not declared. vPos must be declared using a dcl statement. Affected components (*): {}", starred(NAMES_COLOR, read)))]);
        }
        let missing = read & !self.vpos;
        if missing & 0xC != 0 {
            return Some(vec![Fault::new(0x427, format!("vPos does not have .z or .w channels in this shader model. Attempt to read following unavailable component(s) (*): {}", starred(NAMES_COLOR, missing)))]);
        }
        (missing == 0).then(Vec::new)
    }

    /// vFace を `at` 番目の元として読む決まり。
    fn face(&self, opcode: u32, at: usize, swizzle: u32) -> Vec<Fault> {
        let told = |id: u32, text: &str| vec![Fault::new(id, text.to_owned())];
        if swizzle != 0xE4 {
            return told(0x2B3, "vFace register must not specify a swizzle (i.e. default swizzle), as it is an implied scalar.");
        }
        if !self.vface {
            return told(0x3DA, "vFace being read, but not declared. vFace must be declared if it is used:  dcl vFace");
        }
        // if_・break_・setp_ の比較と、cmp の条件。
        if matches!(opcode, 0x29 | 0x2D | SETP) || (opcode == CMP && at == 0) {
            return Vec::new();
        }
        told(0x2B4, "vFace register can only be used as one of the sources to if_(cond), break_(cond), setp_(cond), or the condition in a cmp.")
    }

    /// texld の標本を読む決まり。
    fn sampler(&self, reading: &Reading) -> Option<Vec<Fault>> {
        let index = reading.operand.register.index;
        if reading.operand.register.file != File::Sampler || reading.modifier != 0 {
            return None;
        }
        if index > 15 {
            return Some(vec![Fault::new(0x214, format!("(second source param) Invalid register number: {index}.  Max allowed for this type is 15."))]);
        }
        if !self.samplers.has(index) {
            return Some(vec![Fault::new(0x240, format!("Sampler register s{index} has not been declared."))]);
        }
        Some(Vec::new())
    }
}

/// 勾配を使う命令を実行で決まる流れに置いた誤り。
pub(super) fn dependent() -> Fault {
    Fault::new(0x435, "texld/texldb/texldp/dsx/dsy instructions with r# as source cannot be used inside dynamic conditional 'if' blocks, dynamic conditional subroutine calls, or loop/rep with break*. ".to_owned())
}

/// 標本と勾配の命令の形。
const fn sampling(opcode: u32) -> Option<arithmetic::Shape> {
    let sources = match opcode {
        TEXLD | 0x5F => 2,
        0x5D => 4,
        0x5B | 0x5C => 1,
        CMP | 0x5A => 3,
        _ => return None,
    };
    Some(arithmetic::Shape { sources, reading: arithmetic::Reading::All })
}

/// texkill の書く先の決まり。
fn killed(word: u32, rest: &[u32]) -> Option<Vec<Fault>> {
    let target = Target::from_word(word).filter(|target| rest.is_empty() && !target.saturate)?;
    let index = target.register.index;
    match target.register.file {
        File::Temp if index < 32 => Some(Vec::new()),
        File::Input if index < 10 => Some(Vec::new()),
        File::Constant => Some(vec![Fault::new(0x242, "Invalid register type for destination param.".to_owned())]),
        File::Temp | File::Input | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => None,
    }
}

/// 書く先の決まり。
fn pixel_write(opcode: u32, target: Target, sources: &[Operand]) -> Option<Vec<Fault>> {
    let index = target.register.index;
    let told = |id: u32, text: &str| Some(vec![Fault::new(id, text.to_owned())]);
    let range = |most: u32| Some(vec![Fault::new(0x243, format!("Invalid destination register number: {index}. Max allowed for this register type is {most}."))]);
    if target.saturate && matches!(opcode, TEXLD | 0x5D | 0x5F) {
        return (opcode == TEXLD).then(|| vec![Fault::new(0x38F, "_sat not permitted on tex* instructions.".to_owned())]);
    }
    match target.register.file {
        File::Temp if index < 32 => Some(Vec::new()),
        File::Temp => range(31),
        File::Pixel if index < 4 => Some(Vec::new()),
        File::Pixel => range(3),
        File::Depth if index != 0 || target.saturate => None,
        File::Depth if opcode == TEXLD => told(0x2F6, "oDepth may not be written by the texld[b|p]* instruction."),
        File::Depth if !matches!(opcode, MOV | 0x02) => None,
        File::Depth if target.mask != 15 => told(0x2F7, "Write to oDepth register must not specify any writemask. (Note, this is equivalent to using a full writemask) oDepth is a scalar output, however a specific rgba/xyzw channel does not apply -> the writemask is meaningless. "),
        File::Depth if opcode == MOV && !sources.iter().all(Operand::replicated) => told(0x426, "When writing to oDepth, mov instruction must use replicate swizzle on source parameter(s), in order to select single component. i.e. .x | .y | .z | .w (or rgba equivalent)"),
        File::Depth => Some(Vec::new()),
        File::Input | File::Constant | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Sampler | File::Boolean | File::Misc => None,
    }
}
