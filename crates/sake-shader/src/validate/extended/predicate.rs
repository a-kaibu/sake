//! 2.x の述語 p0 を書く命令と、述語の付いた命令。

use super::super::registers::{File, Source, Target, starred};
use super::*;

/// p0 の書く先と元の語の、成分と修飾の外の部分。
pub(super) const PREDICATE: u32 = 0xB000_1000;

/// 元の語が p0 か (修飾は無いか !)。
pub(super) const fn predicate_source(word: u32) -> bool {
    word & 0xF000_FFFF == PREDICATE && matches!(word >> 24 & 0xF, 0 | 13)
}

impl Shader2x {
    /// setp の検査。
    pub(super) fn compare(&mut self, operands: &[u32]) -> Step {
        let Some((&word, rest)) = operands.split_first() else {
            return Step::Unmeasured;
        };
        let mask = word >> 16 & 0xF;
        let predicate = word & 0xFFF0_FFFF == PREDICATE && mask != 0;
        let temp = Target::from_word(word).filter(|target| target.register.file == File::Temp && !target.saturate);
        if !predicate && temp.is_none() {
            return Step::Unmeasured;
        }
        let Some(sources) = words(rest, 2) else {
            return Step::Unmeasured;
        };
        let Some(mut rules) = self.flow_reads(&sources) else {
            return Step::Unmeasured;
        };
        self.unpriced = self.unpriced.saturating_add(1);
        if predicate {
            self.predicate |= mask;
        } else {
            let Some(written) = temp.and_then(|target| self.compared_temp(target)) else {
                return Step::Unmeasured;
            };
            rules.push(written);
        }
        Step::gather(rules)
    }

    /// p0 でない書く先の setp の誤り。ps_2_x は一時レジスタへ書き、報告しない (setp_temp_dest)。
    fn compared_temp(&mut self, target: Target) -> Option<Vec<Fault>> {
        match &mut self.base {
            Base::Pixel(pixel) => pixel.write(target, 0),
            Base::Vertex(_) => Some(vec![Fault::new(0x2CD, "The setp instruction must write to the predicate register.".to_owned())]),
        }
    }

    /// 2.0 の読みの決まりを `sources` に当てる。
    pub(super) fn flow_reads(&mut self, sources: &[Source]) -> Option<Vec<Vec<Fault>>> {
        match &mut self.base {
            Base::Vertex(vertex) => vertex.flow_reads(sources),
            Base::Pixel(pixel) => pixel.flow_reads(sources),
        }
    }

    /// 述語の付いた命令。書く先の次の語が述語。
    pub(super) fn predicated(&mut self, head: u32, operands: &[u32]) -> Step {
        let Some((&target, rest)) = operands.split_first() else {
            return Step::Unmeasured;
        };
        let Some((&by, rest)) = rest.split_first() else {
            return Step::Unmeasured;
        };
        if !predicate_source(by) {
            return Step::Unmeasured;
        }
        let swizzle = by >> 16 & 0xFF;
        let mut faults = Vec::new();
        if !matches!(swizzle, 0x00 | 0x55 | 0xAA | 0xFF | 0xE4) {
            let id = self.blocks.dialect.pick([0x2A5, 0x29B, 0x2A0, 0x297]);
            faults.push(Fault::new(id, "Source predicate p0 must use one of the following swizzles: .x | .y | .z | .w | .xyzw (same as swizzle not present)".to_owned()));
        } else if self.stage() == Stage::Vertex && self.predicate == 0 {
            let text = format!("Predicate register read, but uninitialized. Note that the predicate register must be written by setp before it is used, and that flow control instructions invalidate the predicate register's contents. Affected components(*): {}", starred(super::super::NAMES_PREDICATE, 15));
            faults.push(Fault::new(0x170, text));
        } else if self.stage() == Stage::Vertex && self.predicate != 15 {
            return Step::Unmeasured;
        }
        self.unpriced = self.unpriced.saturating_add(1);
        let mut plain = Vec::with_capacity(rest.len().saturating_add(1));
        plain.push(target);
        plain.extend_from_slice(rest);
        match self.operate(head & !PREDICATED, &plain, true) {
            Step::Go(held) => Step::gather(vec![faults, held]),
            Step::Stop(fault) if faults.is_empty() => Step::Stop(fault),
            Step::Stop(_) | Step::Unmeasured => Step::Unmeasured,
        }
    }
}

/// 元の語 `count` 個。
pub(super) fn words(operands: &[u32], count: usize) -> Option<Vec<Source>> {
    if operands.len() != count {
        return None;
    }
    operands.iter().map(|&word| Source::from_word(word).filter(|source| !source.relative)).collect()
}
