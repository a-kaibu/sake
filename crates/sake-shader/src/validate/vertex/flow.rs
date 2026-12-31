//! 分岐と計算の命令の検査。

use sake_save::Save;

use super::*;
use crate::validate::registers::Register;

/// 閉じていない流れの一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Flow {
    /// rep。
    Repeat,
    /// else の前の if。
    Then,
    /// else の後。
    Else,
}

impl Vertex {
    /// 繰り返しの始まり (rep)。
    ///
    /// # 契約
    /// - 後: 繰り返しの中ならやめ、番号が範囲の外なら二つの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn open(&mut self, operands: &[u32]) -> Step {
        let &[word] = operands else {
            return Step::Unmeasured;
        };
        let Some(source) = Source::from_word(word).filter(|source| source.register.file == File::Integer && source.straight() && !source.relative && !source.negated) else {
            return Step::Unmeasured;
        };
        if self.open.contains(&Flow::Repeat) {
            let text = "Compiled code results in loop nesting depth that exceeds limit of 1 for target (vs_2_0). ".to_owned();
            return Step::Stop(Fault::limit(Place::Instruction, 0x35E, text));
        }
        // 16 段の分岐と繰り返しを合わせた深さの限りは測っていない。
        if self.ifs() >= MOST_IFS {
            return Step::Unmeasured;
        }
        self.open.push(Flow::Repeat);
        // rep と endrep で五つの枠を使う (cost_rep_vs20)。endrep の無いシェーダーはどのみち誤り。
        self.slots = self.slots.saturating_add(5);
        let index = source.register.index;
        if index <= 15 {
            return Step::fits(true);
        }
        Step::Go(out_of_range(index, 15))
    }

    /// 繰り返しの終わり (endrep)。
    ///
    /// # 契約
    /// - 後: 繰り返しの中でなければやめる @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn close(&mut self, operands: &[u32]) -> Step {
        if !operands.is_empty() {
            return Step::Unmeasured;
        }
        if self.open.last() != Some(&Flow::Repeat) {
            return Step::Stop(Fault::new(0x346, "'endrep' instruction does not match up to a 'rep'. Aborting shader validation. ".to_owned()));
        }
        self.open.pop();
        Step::fits(true)
    }

    /// 閉じていない分岐の数。
    fn ifs(&self) -> usize {
        let mut count: usize = 0;
        for flow in &self.open {
            count = count.saturating_add(usize::from(*flow != Flow::Repeat));
        }
        count
    }

    /// 分岐の始まり (if b#)。誤りがあれば分岐は始まらない (後の endif は対が無い)。
    ///
    /// # 契約
    /// - 後: 真偽の定数でないか、番号が範囲の外か、符号の逆転か、入れ替えがあればその誤り。!b# は合う @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn branch(&mut self, operands: &[u32]) -> Step {
        let &[word] = operands else {
            return Step::Unmeasured;
        };
        let Some(register) = Register::from_word(word).filter(|_| word & 0x8000_E000 == 0x8000_0000) else {
            return Step::Unmeasured;
        };
        let (modifier, swizzle) = (word >> 24 & 0xF, word >> 16 & 0xFF);
        let rules = if register.file == File::Boolean {
            let range = if register.index > 15 { out_of_range(register.index, 15) } else { Vec::new() };
            let negate = match modifier {
                0 | 0xD => Vec::new(),
                1 => vec![Fault::new(0x2B6, "Cannot use negate on source parameter(s) to if instruction.".to_owned())],
                _ => return Step::Unmeasured,
            };
            let mixed = if swizzle == 0xE4 {
                Vec::new()
            } else {
                vec![Fault::new(0x3BA, "Const bool (b#) parameter to if instruction must specify default swizzle (.xyzw, or none specified.) ".to_owned())]
            };
            vec![range, negate, mixed]
        } else {
            vec![vec![Fault::new(0x399, "if requires parameter (the branch condition) to be boolean constant register (b#). ".to_owned())]]
        };
        let step = Step::gather(rules);
        if step != Step::Go(Vec::new()) {
            return step;
        }
        let depth = self.ifs().saturating_add(1);
        if depth >= MOST_IFS && self.open.contains(&Flow::Repeat) {
            return Step::Unmeasured;
        }
        self.deepest = self.deepest.max(depth);
        self.open.push(Flow::Then);
        self.slots = self.slots.saturating_add(3);
        step
    }

    /// else。
    ///
    /// # 契約
    /// - 後: 一番内側が else の前の if でなければやめる @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn otherwise(&mut self, operands: &[u32]) -> Step {
        if !operands.is_empty() {
            return Step::Unmeasured;
        }
        let text = match self.open.last() {
            Some(Flow::Then) => {
                self.open.pop();
                self.open.push(Flow::Else);
                self.slots = self.slots.saturating_add(1);
                return Step::fits(true);
            }
            Some(Flow::Else) => (0x383, "'else' already used for current 'if' construct. Aborting shader validation. "),
            Some(Flow::Repeat) | None => (0x382, "'else' instruction does not match up to an 'if'. Aborting shader validation. "),
        };
        Step::Stop(Fault::new(text.0, text.1.to_owned()))
    }

    /// endif。
    ///
    /// # 契約
    /// - 後: 一番内側が if でなければやめる @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn join(&mut self, operands: &[u32]) -> Step {
        if !operands.is_empty() {
            return Step::Unmeasured;
        }
        if !matches!(self.open.last(), Some(Flow::Then | Flow::Else)) {
            return Step::Stop(Fault::new(0x349, "'endif' instruction does not match up to an 'if' or 'else'. Aborting shader validation. ".to_owned()));
        }
        self.open.pop();
        self.slots = self.slots.saturating_add(1);
        Step::fits(true)
    }

    /// 真偽の定数の定義 (defb) を覚える。
    ///
    /// # 契約
    /// - 後: 番号が範囲の外か、値が 0 と 1 でないか、二度目ならその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Step)]
    pub(super) fn define_boolean(&mut self, word: u32, value: u32) -> Step {
        let Some(Target { register, mask: 15, saturate: false }) = Target::from_word(word) else {
            return Step::Unmeasured;
        };
        if register.file != File::Boolean {
            return Step::Unmeasured;
        }
        if register.index > 15 {
            return Step::fault(Fault::new(0x3F1, format!("Invalid constant bool (b#) register num: {}. Max allowed is 15.", register.index)));
        }
        let wrong = if value > 1 {
            vec![Fault::new(0x3E8, format!("b{} must only be defined as true (0x00000001) or false (0x00000000). ", register.index))]
        } else {
            Vec::new()
        };
        let twice = if self.booleans >> register.index & 1 == 0 {
            Vec::new()
        } else {
            vec![Fault::new(0x258, format!("b{} already def'd in the shader. ", register.index))]
        };
        self.booleans |= 1 << register.index;
        Step::gather(vec![wrong, twice])
    }

    /// 算術の命令。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令か書き方なら `None`
    /// - 後: 使った枠と書いた成分を覚え、破った決まりの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(sake::guests d3d9perf::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Step>)]
    pub(super) fn arithmetic(&mut self, opcode: u32, operands: &[u32]) -> Option<Step> {
        let shape = self.edition.shape(opcode)?;
        let (target, sources) = parts(operands, shape.sources, self.edition == Edition::Two)?;
        self.slots = self.slots.saturating_add(shape.slots);
        self.beyond |= sources.iter().any(|source| source.register.file == File::Constant && !source.relative && source.register.index > 255);
        if target.saturate {
            let text = "Reserved bit(s) set in destination parameter token!  Aborting validation.".to_owned();
            let stop = Step::Stop(Fault { place: Place::Word, limit: false, id: 0x133, text });
            return (self.edition == Edition::Two).then_some(stop);
        }
        let [same, mask] = macro_faults(MACROS, opcode, target, &sources);
        let mut rules = vec![same, mask, self.ports(&sources)?, self.scalars(opcode, &sources)?];
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            reads.extend(self.reads(source, at, shape.reads, target.mask)?);
        }
        rules.push(reads);
        rules.push(self.write(opcode, target, &sources)?);
        Some(Step::gather(rules))
    }

    /// 一つの命令が読む定数と入力の数の決まり。
    ///
    /// # 契約
    /// - 拒む: vs_1_1 で二つ以上の違うものを読むか、相対の番地と別の定数を一緒に読めば `None`
    /// - 後: 二つ以上の違う定数か入力を読めばその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    fn ports(&self, sources: &[Source]) -> Option<Vec<Fault>> {
        let (constants, inputs) = (distinct(sources, |file| file == File::Constant), distinct(sources, |file| file == File::Input));
        let relative = sources.iter().filter(|source| source.relative).count();
        let direct = sources.iter().filter(|source| source.register.file == File::Constant && !source.relative).count();
        if relative > 0 && (direct > 0 || constants > 1) {
            return None;
        }
        match (constants > 1, inputs > 1, self.edition) {
            (false, false, _) => Some(Vec::new()),
            (true, false, Edition::Two) => Some(vec![Fault::new(0x189, format!("{constants} different constant registers (c#) read by instruction.  Max. different constant registers readable per instruction is 1. (There is one exception: this rule does not apply to the SINCOS instruction.)"))]),
            (false, true, Edition::Two) => Some(vec![Fault::new(0x188, format!("{inputs} different input registers (v#) read by instruction.  Max. different input registers readable per instruction is 1. "))]),
            (true, true, _) | (_, _, Edition::One) => None,
        }
    }

    /// 一つの成分を読む命令の元の決まり。
    ///
    /// # 契約
    /// - 拒む: vs_1_1 で破れば `None`、二つの元が破っても (測っていないので) `None`
    /// - 後: 一つの成分を並べたのでない元があればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    fn scalars(&self, opcode: u32, sources: &[Source]) -> Option<Vec<Fault>> {
        let mixed = sources.iter().filter(|source| !source.replicated()).count();
        match (Edition::scalar_name(opcode), mixed, self.edition) {
            (None, _, _) | (Some(_), 0, _) => Some(Vec::new()),
            (Some(name), 1, Edition::Two) => Some(vec![Fault::new(0x31A, format!("{name} requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)"))]),
            (Some(_), _, _) => None,
        }
    }
}
