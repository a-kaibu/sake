//! vs_3_0 の流れの命令と述語。

use super::blocks::{self, Block, Moved};
use super::operand::{Operand, sources};
use super::*;

/// 条件の呼び出し callnz。
const CALLNZ: u32 = 0x1A;
/// 繰り返し loop。
const LOOP: u32 = 0x1B;
/// ret。
const RET: u32 = 0x1C;
/// endloop。
const ENDLOOP: u32 = 0x1D;
/// label。
const LABEL: u32 = 0x1E;
/// 回数の繰り返し rep。
const REP: u32 = 0x26;
/// endrep。
const ENDREP: u32 = 0x27;
/// 分岐 if。
const IF: u32 = 0x28;
/// 比較の分岐。
const IFC: u32 = 0x29;
/// else。
const ELSE: u32 = 0x2A;
/// endif。
const ENDIF: u32 = 0x2B;
/// break。
const BREAK: u32 = 0x2C;
/// 比較の break。
const BREAKC: u32 = 0x2D;
/// 述語の break。
const BREAKP: u32 = 0x60;
/// 呼び出し call。
const CALL: u32 = 0x19;
/// aL の語。
pub(super) const COUNTER: u32 = 0xF0E4_0800;

/// 条件の語。
#[derive(Clone, Copy)]
enum Condition {
    /// 真偽の定数 b#。
    Fixed,
    /// 述語 p0 の入れ替え。
    Predicate(u32),
}

/// 条件の語 `word`。
///
/// # 契約
/// - 拒む: 番号 15 までの入れ替えの無い b# か p0 でないか、そのままか ! の外の修飾なら `None`
/// - 後: 種類 @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
fn condition(word: u32) -> Option<Condition> {
    if !matches!(word >> 24 & 0xF, 0 | 13) {
        return None;
    }
    if word & 0xF000_FFFF == 0xB000_1000 {
        return Some(Condition::Predicate(word >> 16 & 0xFF));
    }
    let register = Register::from_word(word)?;
    (word & 0x8000_E000 == 0x8000_0000 && register.file == File::Boolean && register.index < 16 && word >> 16 & 0xFF == 0xE4).then_some(Condition::Fixed)
}

/// 番号の語 `word` の番号 (l#)。
const fn label_number(word: u32) -> Option<u32> {
    if word & 0xFFFF_F800 == 0xA0E4_1000 { Some(word & 0x7FF) } else { None }
}

/// label の番号 2048 以上の語か (レジスタの種類の上の桁にあふれて、l# でなくなる)。
const fn past_labels(word: u32) -> bool {
    word & 0xFFFF_F800 == 0xA0E4_1800
}

/// 一つの成分を並べたのでない元ごとの誤り。
fn unreplicated(name: &str, found: &[Operand]) -> Vec<Fault> {
    let mut faults = Vec::new();
    for source in found {
        if !source.replicated() {
            faults.push(Fault::new(0x31B, format!("{name} requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)")));
        }
    }
    faults
}

impl Vertex3 {
    /// 流れの命令 `opcode` (比較の種類は `compare`)。
    ///
    /// # 契約
    /// - 拒む: 測っていない書き方なら `Unmeasured`
    /// - 後: 合えば空の `Go`、測った誤りなら報告 @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32, &[u32]) -> Step)]
    pub(super) fn control(&mut self, opcode: u32, compare: u32, operands: &[u32]) -> Step {
        let moved = match (opcode, operands) {
            (REP, [word]) => return self.rep(*word),
            (LOOP, [COUNTER, word]) if integer(*word) == Some(true) => self.blocks.repeat(Block::Counted),
            (ENDREP, []) => self.blocks.end_repeat(Block::Repeat),
            (ENDLOOP, []) => self.blocks.end_repeat(Block::Counted),
            (IF, [word]) => return self.plain_branch(*word),
            (IFC, _) if (1..=6).contains(&compare) => return self.compared(operands, "if_cmp", true),
            (BREAKC, _) if (1..=6).contains(&compare) => return self.compared(operands, "break_cmp", false),
            (ELSE, []) => self.blocks.otherwise(),
            (ENDIF, []) => self.blocks.end_branch(),
            (BREAK, []) => return Step::Go(self.outside()),
            (BREAKP, [word]) => return self.break_if(*word),
            (CALL, [word]) if past_labels(*word) => return Step::fault(Fault::new(0x3AB, "call requires first parameter to be label (l#). ".to_owned())),
            (LABEL, [word]) if past_labels(*word) => return self.unnamed(),
            (CALL, [word]) => match label_number(*word) {
                Some(number) => self.blocks.call(number),
                None => Moved::Unmeasured,
            },
            (CALLNZ, [word, by]) => match (label_number(*word), condition(*by)) {
                (Some(number), Some(Condition::Fixed | Condition::Predicate(0x00 | 0x55 | 0xAA | 0xFF))) => self.blocks.call(number),
                _ => Moved::Unmeasured,
            },
            (LABEL, [word]) => match label_number(*word) {
                Some(number) => self.blocks.start(number),
                None => Moved::Unmeasured,
            },
            (RET, []) => self.blocks.ret(),
            _ => Moved::Unmeasured,
        };
        match moved {
            Moved::Done => Step::fits(true),
            Moved::Stop(fault) => Step::Stop(fault),
            Moved::Unmeasured => Step::Unmeasured,
        }
    }

    /// 番号が l2047 を超えた label。呼び出し先は始まるが、番号は無い (label_2048)。
    fn unnamed(&mut self) -> Step {
        match self.blocks.start(blocks::UNNAMED) {
            Moved::Done => Step::fault(Fault::new(0x3A9, "label instruction requires parameter to be label (l#). ".to_owned())),
            Moved::Stop(_) | Moved::Unmeasured => Step::Unmeasured,
        }
    }

    fn rep(&mut self, word: u32) -> Step {
        let Some(fits) = integer(word) else {
            return Step::Unmeasured;
        };
        let faults = if fits {
            Vec::new()
        } else {
            let text = format!("Invalid reg num: {} for first source param. Max allowed for this type is 15.", word & 0x7FF);
            vec![Fault::new(0x2AB, text.clone()), Fault::new(0x2AF, text)]
        };
        match self.blocks.repeat(Block::Repeat) {
            Moved::Done => Step::Go(faults),
            Moved::Stop(fault) if faults.is_empty() => Step::Stop(fault),
            Moved::Stop(_) | Moved::Unmeasured => Step::Unmeasured,
        }
    }

    fn plain_branch(&mut self, word: u32) -> Step {
        let dynamic = match condition(word) {
            Some(Condition::Fixed) => false,
            Some(Condition::Predicate(0x00 | 0x55 | 0xAA | 0xFF)) => true,
            // 入れ替えの無い p0 の分岐は始まらない (if_pred_full)。
            Some(Condition::Predicate(0xE4)) => {
                return Step::fault(Fault::new(0x3C0, "Predicate register (p0) parameter to if instruction must specify replicate swizzle in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned()));
            }
            Some(Condition::Predicate(_)) | None => return Step::Unmeasured,
        };
        match self.blocks.branch(dynamic) {
            Moved::Done => Step::fits(true),
            Moved::Stop(fault) => Step::Stop(fault),
            Moved::Unmeasured => Step::Unmeasured,
        }
    }

    /// 二つの元を比べる if と break。誤りがあっても分岐は始まる。
    fn compared(&mut self, operands: &[u32], name: &str, opens: bool) -> Step {
        let Some(found) = sources(operands, 2) else {
            return Step::Unmeasured;
        };
        let Some(mut faults) = self.flow_reads(&found) else {
            return Step::Unmeasured;
        };
        let mut all = unreplicated(name, &found);
        all.append(&mut faults);
        if opens {
            match self.blocks.branch(true) {
                Moved::Done => {}
                Moved::Stop(fault) if all.is_empty() => return Step::Stop(fault),
                Moved::Stop(_) | Moved::Unmeasured => return Step::Unmeasured,
            }
            return Step::Go(all);
        }
        Step::gather(vec![all, self.outside()])
    }

    /// 元の読みと、定数と入力の数の誤り。
    fn flow_reads(&mut self, found: &[Operand]) -> Option<Vec<Fault>> {
        let mut rules = vec![super::arithmetic::ports(found)?];
        for source in found {
            if source.relative {
                return None;
            }
            rules.push(self.reads(MOV, source, 15)?);
        }
        match Step::gather(rules) {
            Step::Go(faults) => Some(faults),
            Step::Stop(_) | Step::Unmeasured => None,
        }
    }

    /// 繰り返しの外の break の誤り。
    fn outside(&self) -> Vec<Fault> {
        if self.blocks.breakable() {
            return Vec::new();
        }
        vec![Fault::new(0x387, "'break' instruction not within a local loop/rep construct. Aborting shader validation. ".to_owned())]
    }

    fn break_if(&self, word: u32) -> Step {
        match condition(word) {
            Some(Condition::Predicate(0x00 | 0x55 | 0xAA | 0xFF)) => Step::Go(self.outside()),
            Some(Condition::Predicate(0xE4)) if self.blocks.breakable() => Step::fault(Fault::new(0x31B, "breakp requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned())),
            _ => Step::Unmeasured,
        }
    }
}

/// 整数の定数の語なら、番号が 15 までか。
fn integer(word: u32) -> Option<bool> {
    let register = Register::from_word(word)?;
    (word & 0xFFFF_E000 == 0xF0E4_0000 && register.file == File::Integer).then_some(register.index < 16)
}
