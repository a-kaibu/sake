//! 2.x の流れの命令。入れ子と呼び出し先は [`Blocks`] が覚え、元の語の決まりは 2.0 のもの。

use super::super::blocks::{Block, Moved, UNNAMED};
use super::super::flow_words::{CALL, ENDIF, ENDLOOP, IF, LOOP, RET};
use super::super::vertex::{boolean_condition, if_condition, loop_faults, out_of_range, repeat_count, second_out_of_range};
use super::predicate::{predicate_source, words};
use super::*;

const CALLNZ: u32 = 0x1A;
const REP: u32 = 0x26;
const ENDREP: u32 = 0x27;
const IFC: u32 = 0x29;
const ELSE: u32 = 0x2A;
const BREAK: u32 = 0x2C;
const BREAKC: u32 = 0x2D;
const BREAKP: u32 = 0x60;

/// 番号の語 `word` の番号 (.xyzw の l#)。
const fn label_number(word: u32) -> Option<u32> {
    if word & 0xFFFF_F000 == 0xA0E4_1000 { Some(word & 0xFFF) } else { None }
}

/// 一つの成分を並べた入れ替えか。
const fn replicated(swizzle: u32) -> bool {
    matches!(swizzle, 0x00 | 0x55 | 0xAA | 0xFF)
}

/// 入れ子の結果と、読みの誤り `faults` から答え。
fn moved(moved: Moved, faults: Vec<Fault>) -> Step {
    match moved {
        Moved::Done => Step::Go(faults),
        Moved::Stop(fault) if faults.is_empty() => Step::Stop(fault),
        Moved::Stop(_) | Moved::Unmeasured => Step::Unmeasured,
    }
}

impl Shader2x {
    /// 流れの命令 `head`。
    pub(super) fn control(&mut self, head: u32, operands: &[u32]) -> Step {
        let (opcode, compare) = (head & 0xFFFF, head >> 16 & 0xFF);
        if head & PREDICATED != 0 {
            return Step::Unmeasured;
        }
        match (opcode, operands) {
            (REP, &[word]) => self.rep(word),
            (LOOP, &[counter, word]) => self.counted_loop(counter, word),
            (ENDREP, []) => moved(self.blocks.end_repeat(Block::Repeat), Vec::new()),
            (ENDLOOP, []) => moved(self.blocks.end_repeat(Block::Counted), Vec::new()),
            (IF, &[word]) => self.plain_branch(word),
            (IFC, _) if (1..=6).contains(&compare) => self.compared(operands, "if_cmp", true),
            (BREAKC, _) if (1..=6).contains(&compare) => self.compared(operands, "break_cmp", false),
            (ELSE, []) => {
                self.cost(1);
                moved(self.blocks.otherwise(), Vec::new())
            }
            (ENDIF, []) => {
                self.cost(1);
                moved(self.blocks.end_branch(), Vec::new())
            }
            (BREAK, []) => self.leave(Vec::new()),
            (BREAKP, &[word]) => self.break_if(word),
            (CALL, &[word]) => {
                self.cost(2);
                self.call(word, false)
            }
            (CALLNZ, &[word, condition]) => self.call_if(word, condition),
            (LABEL, &[word]) => self.label(word),
            (RET, []) => {
                self.cost(1);
                moved(self.blocks.ret(), Vec::new())
            }
            _ => Step::Unmeasured,
        }
    }

    /// 2.0 で測った流れの命令の枠 `slots`。ps は測っていない。
    const fn cost(&mut self, slots: u32) {
        match &mut self.base {
            Base::Vertex(vertex) => vertex.cost(slots),
            Base::Pixel(_) => self.unpriced = self.unpriced.saturating_add(1),
        }
    }

    fn rep(&mut self, word: u32) -> Step {
        let Some(index) = repeat_count(word) else {
            return Step::Unmeasured;
        };
        let faults = match self.stage() {
            _ if index <= 15 => Vec::new(),
            Stage::Vertex => out_of_range(index, 15),
            Stage::Pixel => vec![Fault::new(0xC8, format!("(Source param) Invalid register number: {index}. Max allowed for this type is 15."))],
        };
        self.cost(5);
        moved(self.blocks.repeat(Block::Repeat), faults)
    }

    fn counted_loop(&mut self, counter: u32, word: u32) -> Step {
        let Some(faults) = loop_faults(counter, word) else {
            return Step::Unmeasured;
        };
        self.cost(5);
        moved(self.blocks.repeat(Block::Counted), faults)
    }

    /// 静的な分岐を始める。
    fn fixed_branch(&mut self) -> Moved {
        let (held, count) = self.blocks.ifs(false);
        // 繰り返しや呼び出しと合わせた 16 段の限りは測っていない。
        if held.saturating_add(count) >= 16 && (self.blocks.loops() > 0 || held > 0) {
            return Moved::Unmeasured;
        }
        let moved = self.blocks.branch(false);
        if moved == Moved::Done {
            self.deepest = self.deepest.max(held.saturating_add(count).saturating_add(1));
        }
        moved
    }

    fn plain_branch(&mut self, word: u32) -> Step {
        self.cost(3);
        if predicate_source(word) {
            let swizzle = word >> 16 & 0xFF;
            // 入れ替えの無い p0 の分岐は始まらない (if_pred_full)。
            if swizzle == 0xE4 {
                let id = self.blocks.dialect.pick([0x3C0, 0x3B5, 0x3BB, 0x3B0]);
                return Step::fault(Fault::new(id, "Predicate register (p0) parameter to if instruction must specify replicate swizzle in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned()));
            }
            if !replicated(swizzle) || self.predicate == 0 {
                return Step::Unmeasured;
            }
            return moved(self.blocks.branch(true), Vec::new());
        }
        let other = Fault::new(0x398, "if requires parameter (the branch condition) to be boolean constant register (b#), or predicate register (p0). ".to_owned());
        let Some(step) = if_condition(word, other) else {
            return Step::Unmeasured;
        };
        if step != Step::Go(Vec::new()) {
            // 誤りがあれば分岐は始まらない。ps の誤りは測っていない。
            return if self.stage() == Stage::Vertex { step } else { Step::Unmeasured };
        }
        moved(self.fixed_branch(), Vec::new())
    }

    /// if_cmp と break_cmp。
    fn compared(&mut self, operands: &[u32], name: &str, opens: bool) -> Step {
        let Some(sources) = words(operands, 2) else {
            return Step::Unmeasured;
        };
        let mut faults = Vec::new();
        for (source, position) in sources.iter().zip(["First", "Second"]) {
            if source.replicated() {
                continue;
            }
            faults.push(match self.stage() {
                Stage::Vertex => Fault::new(0x31A, format!("{name} requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)")),
                Stage::Pixel => Fault::new(0x1A6, format!("({position} source param) {name} requires replicate swizzle for this parameter in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)")),
            });
        }
        let Some(rules) = self.flow_reads(&sources) else {
            return Step::Unmeasured;
        };
        let Step::Go(mut read) = Step::gather(rules) else {
            return Step::Unmeasured;
        };
        faults.append(&mut read);
        self.unpriced = self.unpriced.saturating_add(1);
        if opens { moved(self.blocks.branch(true), faults) } else { self.leave(faults) }
    }

    /// break の類。
    fn leave(&mut self, mut faults: Vec<Fault>) -> Step {
        self.unpriced = self.unpriced.saturating_add(1);
        match self.blocks.broken() {
            Ok(false) => {}
            // break の前の texld の誤りと重なる形は測っていない。
            Ok(true) => faults.push(Fault::new(0x436, "texld/texldb/texldp/dsx/dsy instructions with r# as source cannot be used inside dynamic conditional 'if' blocks, dynamic conditional subroutine calls, or rep with break*. ".to_owned())),
            Err(_) => return Step::Unmeasured,
        }
        if !self.blocks.breakable() {
            let (id, constructs) = match self.stage() {
                Stage::Vertex => (0x384, "loop/rep"),
                Stage::Pixel => (0x37E, "rep/endrep"),
            };
            faults.push(Fault::new(id, format!("'break' instruction not within a local {constructs} construct. Aborting shader validation. ")));
        }
        Step::Go(faults)
    }

    fn break_if(&mut self, word: u32) -> Step {
        if !predicate_source(word) || self.predicate == 0 {
            return Step::Unmeasured;
        }
        let swizzle = word >> 16 & 0xFF;
        if replicated(swizzle) {
            return self.leave(Vec::new());
        }
        if swizzle != 0xE4 || !self.blocks.breakable() {
            return Step::Unmeasured;
        }
        Step::fault(match self.stage() {
            Stage::Vertex => Fault::new(0x31A, "breakp requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned()),
            Stage::Pixel => Fault::new(0x1A6, "(Source param) breakp requires replicate swizzle for this parameter in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned()),
        })
    }

    fn call(&mut self, word: u32, dynamic: bool) -> Step {
        let Some(number) = label_number(word) else {
            return Step::Unmeasured;
        };
        if number >= 2048 {
            let (id, text) = match self.stage() {
                Stage::Vertex => (0x3A7, "call requires first parameter to be label (l#). "),
                Stage::Pixel => (0x39F, "call requires the first parameter to be a label (l#). "),
            };
            return Step::fault(Fault::new(id, text.to_owned()));
        }
        // vs_2_x の番号は 15 まで (label_16)。
        if self.stage() == Stage::Vertex && number > 15 {
            return Step::Go(out_of_range(number, 15));
        }
        moved(self.blocks.call(number, dynamic), Vec::new())
    }

    fn call_if(&mut self, word: u32, condition: u32) -> Step {
        self.cost(3);
        if predicate_source(condition) {
            return if replicated(condition >> 16 & 0xFF) && self.predicate != 0 { self.call(word, true) } else { Step::Unmeasured };
        }
        let mixed = Fault::new(0x3B7, "Parameter(s) for callnz instruction must specify default swizzle (.xyzw, or none specified.).  The exception is if the condition is the predicate register, p0, in which case a replicate swizzle must be used in order to select a component. i.e. .x | .y | .z | .w (or rgba equivalent)".to_owned());
        let other = Fault::new(0x397, "callnz requires second source parameter (the condition) to be boolean constant register (b#), or predicate register (p0). ".to_owned());
        let Some(rules) = boolean_condition(condition, second_out_of_range, "callnz", mixed, other) else {
            return Step::Unmeasured;
        };
        // 呼び出しと条件の両方に誤りがある形の順は測っていない。
        let entered = self.call(word, false);
        let none = Step::Go(Vec::new());
        if entered == none {
            rules
        } else if rules == none {
            entered
        } else {
            Step::Unmeasured
        }
    }

    fn label(&mut self, word: u32) -> Step {
        let Some(number) = label_number(word) else {
            return Step::Unmeasured;
        };
        let stage = self.stage();
        let faults = if number >= 2048 {
            let id = self.blocks.dialect.pick([0x3A9, 0x3A1, 0x3A5, 0x203]);
            vec![Fault::new(id, "label instruction requires parameter to be label (l#). ".to_owned())]
        } else if stage == Stage::Vertex && number > 15 {
            out_of_range(number, 15)
        } else {
            return moved(self.blocks.start(number), Vec::new());
        };
        moved(self.blocks.start(UNNAMED), faults)
    }
}
