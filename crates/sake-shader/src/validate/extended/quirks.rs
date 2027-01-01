//! 2.x だけの、2.0 の検査に渡す前に決まる誤り。

use super::super::flow_words::{ENDLOOP, LOOP, LOOP_COUNTER};
use super::super::registers::{File, Register};
use super::super::Place;
use super::*;

const SUB: u32 = 0x03;
const TEXLDL: u32 = 0x5F;
const MOVA: u32 = 0x2E;
const SINCOS: u32 = 0x25;

/// 続けられない誤り。
fn stop(id: u32, text: &str) -> Step {
    Step::Stop(Fault::new(id, text.to_owned()))
}

impl Shader2x {
    /// 版に無い命令。続けて検査する。
    pub(super) fn absent_instruction(&mut self) -> Step {
        let Base::Pixel(pixel) = &mut self.base else {
            return Step::Unmeasured;
        };
        pixel.reject();
        Step::fault(Fault::new(0xBE, "Instruction not supported by version ps_2_x pixel shader.".to_owned()))
    }

    /// 元や命令の種類だけで決まる誤り。流れと述語より先に見る。
    pub(super) fn refused(&mut self, opcode: u32) -> Option<Step> {
        match self.stage() {
            Stage::Vertex if matches!(opcode, SUB | 0x41 | 0x50 | 0x58 | 0x5A..=0x5C) => Some(stop(0x128, "Unrecognized instruction. Aborting vertex shader validation.")),
            Stage::Vertex if opcode == TEXLDL => Some(Step::fault(Fault::new(0x28F, "Instruction not supported by version vs_2_x shader.".to_owned()))),
            // ps_2_x に無い、lit・slt・sge・dst・sgn・mova・expp・logp。
            Stage::Pixel if matches!(opcode, 0x0C | 0x0D | 0x10 | 0x11 | 0x22 | 0x2E | 0x4E | 0x4F) => Some(stop(0x006, "Unrecognized instruction. Aborting pixel shader validation.")),
            Stage::Pixel if matches!(opcode, SUB | 0x50 | TEXLDL) => Some(self.absent_instruction()),
            Stage::Pixel if matches!(opcode, LOOP | ENDLOOP) => Some(self.absent_instruction()),
            Stage::Vertex | Stage::Pixel => None,
        }
    }

    /// 述語を外した命令の、元と書く先だけで決まる誤り。
    pub(super) fn quirk(&self, opcode: u32, operands: &[u32]) -> Option<Step> {
        let stage = self.stage();
        if opcode == SINCOS {
            // 元が三つの sincos は測っていない。
            if operands.len() == 4 {
                return Some(Step::Unmeasured);
            }
            let id = match stage {
                Stage::Vertex => 0x29D,
                Stage::Pixel => 0xBF,
            };
            return Some(Step::fault(Fault::new(id, "Invalid parameter count.".to_owned())));
        }
        let (&target, sources) = operands.split_first()?;
        if stage == Stage::Vertex && opcode == MOVA && Target::from_word(target).is_some_and(|target| target.register.file != File::Address) {
            return Some(Step::fault(Fault::new(0x174, "mova instruction can only write to the address register.".to_owned())));
        }
        if stage == Stage::Pixel && sources.iter().any(|&word| word & 0x8000_2000 == 0x8000_2000 && word != LOOP_COUNTER) {
            // ps の相対の番地は、初めの元の予約のビット (relative_loop)。
            return Some(match sources.first() {
                Some(&first) if first & 0x2000 != 0 => Step::Stop(Fault { place: Place::Word, limit: false, id: 0x004, text: "Reserved bit(s) set in source 1 parameter token!  Aborting validation.".to_owned() }),
                _ => Step::Unmeasured,
            });
        }
        if stage == Stage::Vertex && Target::from_word(target).is_some_and(|target| target.saturate) {
            return Some(Step::fault(Fault::new(0x177, "Dst modifiers not allowed for vertex shaders.".to_owned())));
        }
        // vPos と vFace は ps_2_x に無い元。
        if stage == Stage::Pixel && sources.iter().any(|&word| Register::from_word(word).is_some_and(|register| register.file == File::Misc)) {
            let position = if sources.len() == 1 { "Source" } else { "First source" };
            return Some(Step::fault(Fault::new(0xC7, format!("({position} param) Invalid source register type for instruction."))));
        }
        let &[source] = sources else {
            return None;
        };
        if opcode != MOV {
            return None;
        }
        if source == LOOP_COUNTER {
            return Some(match stage {
                Stage::Vertex if self.blocks.counting() == Some(true) => Step::fault(Fault::new(0x2A8, "Invalid reg type for first source param.".to_owned())),
                Stage::Vertex => Step::Unmeasured,
                Stage::Pixel => Step::fault(Fault::new(0xC7, "(Source param) Invalid source register type for instruction.".to_owned())),
            });
        }
        if matches!(source >> 24 & 0xF, 11 | 12) {
            return Some(Step::fault(match stage {
                Stage::Vertex => Fault::new(0x2B9, "Invalid src mod for first source param.".to_owned()),
                Stage::Pixel => Fault::new(0xC9, "(Source param) Invalid source modifier.".to_owned()),
            }));
        }
        None
    }
}
