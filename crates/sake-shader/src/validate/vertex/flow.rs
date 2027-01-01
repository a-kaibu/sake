//! 繰り返しと分岐の検査。

use sake_save::Save;

use super::*;
use crate::validate::registers::Register;
use crate::validate::{CALL, ENDLOOP, LOOP, LOOP_COUNTER};

/// 閉じていない流れの一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Flow {
    /// rep。
    Repeat,
    /// loop。
    Counted,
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
        let Some(index) = repeat_count(word) else {
            return Step::Unmeasured;
        };
        if self.looping() {
            return nested_loop();
        }
        // 16 段の分岐と繰り返しを合わせた深さの限りは測っていない。
        if self.ifs() >= MOST_IFS {
            return Step::Unmeasured;
        }
        self.open.push(Flow::Repeat);
        // rep と endrep で五つの枠を使う (cost_rep_vs20)。endrep の無いシェーダーはどのみち誤り。
        self.slots = self.slots.saturating_add(5);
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
    pub(super) fn ifs(&self) -> usize {
        let mut count: usize = 0;
        for flow in &self.open {
            count = count.saturating_add(usize::from(matches!(flow, Flow::Then | Flow::Else)));
        }
        count
    }

    /// 流れの命令 `opcode`。
    ///
    /// # 契約
    /// - 後: 命令ごとの答え @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Step)]
    pub(super) fn control(&mut self, opcode: u32, operands: &[u32]) -> Step {
        match opcode {
            REP => self.open(operands),
            ENDREP => self.close(operands),
            LOOP => self.open_loop(operands),
            ENDLOOP => self.close_loop(operands),
            IF => self.branch(operands),
            ELSE => self.otherwise(operands),
            ENDIF => self.join(operands),
            CALL => self.call(operands),
            CALLNZ => self.call_if(operands),
            LABEL => self.label(operands),
            _ => self.ret(operands),
        }
    }

    /// 繰り返しの中か (呼び出し先は、呼び出した所の繰り返しを引き継ぐ)。
    pub(super) fn looping(&self) -> bool {
        self.open.iter().any(|flow| matches!(flow, Flow::Repeat | Flow::Counted)) || self.subroutines.inside_loop()
    }

    /// 閉じていない繰り返しと分岐の誤り。
    ///
    /// # 契約
    /// - 後: rep か loop が残ればその誤り、if が残ればその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    pub(super) fn unclosed(&self) -> [Vec<Fault>; 2] {
        let (mut repeat, mut branch) = (Vec::new(), Vec::new());
        if self.open.contains(&Flow::Repeat) {
            repeat.push(Fault::shader(0x38B, "End of shader reached and 'rep' construct was not completed with a 'endrep'. ".to_owned()));
        }
        if self.open.contains(&Flow::Counted) {
            repeat.push(Fault::shader(0x38B, "End of shader reached and 'loop' construct was not completed with a 'endloop'. ".to_owned()));
        }
        if self.ifs() > 0 {
            branch.push(Fault::shader(0x38C, "End of shader reached and 'if' construct was not completed with 'else'/'endif'. ".to_owned()));
        }
        [repeat, branch]
    }

    /// aL を読む所の誤り。
    ///
    /// # 契約
    /// - 拒む: 呼び出し先に loop の中の呼び出しと外の呼び出しがあれば (報告を測っていないので) `None`
    /// - 後: loop の中でも、全ての呼び出しが loop の中の呼び出し先でもなければその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    pub(super) fn counter(&self) -> Option<Vec<Fault>> {
        let counted = match self.edition {
            Edition::Extended => self.looped?,
            Edition::One | Edition::Two => self.open.contains(&Flow::Counted) || self.subroutines.counted()?,
        };
        if counted {
            return Some(Vec::new());
        }
        let text = "aL can only be referenced in the following scenarios: (1) inside a loop/endloop block, or (2) in a subroutine for which in all cases some call below in the stack is in a loop/endloop block. ";
        Some(vec![Fault::new(0x2C1, text.to_owned())])
    }

    /// loop aL, i#。元に誤りがあっても繰り返しは始まる (loop_swapped)。
    ///
    /// # 契約
    /// - 後: 繰り返しの中ならやめ、一つ目が aL でないか二つ目が整数の定数でないか番号が範囲の外ならその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn open_loop(&mut self, operands: &[u32]) -> Step {
        let &[counter, word] = operands else {
            return Step::Unmeasured;
        };
        if self.looping() {
            return nested_loop();
        }
        if self.ifs() >= MOST_IFS {
            return Step::Unmeasured;
        }
        let Some(faults) = loop_faults(counter, word) else {
            return Step::Unmeasured;
        };
        self.open.push(Flow::Counted);
        // loop と endloop で五つの枠を使う (cost_loop)。
        self.slots = self.slots.saturating_add(5);
        Step::Go(faults)
    }

    /// endloop。
    ///
    /// # 契約
    /// - 後: 一番内側が loop でなければやめる @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn close_loop(&mut self, operands: &[u32]) -> Step {
        if !operands.is_empty() {
            return Step::Unmeasured;
        }
        if self.open.last() != Some(&Flow::Counted) {
            return Step::Stop(Fault::new(0x33F, "'endloop' instruction does not match up to an 'loop'. Aborting shader validation. ".to_owned()));
        }
        self.open.pop();
        Step::fits(true)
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
        let other = Fault::new(0x399, "if requires parameter (the branch condition) to be boolean constant register (b#). ".to_owned());
        let Some(step) = if_condition(word, other) else {
            return Step::Unmeasured;
        };
        if step != Step::Go(Vec::new()) {
            return step;
        }
        let depth = self.ifs().saturating_add(1);
        // 繰り返しや呼び出しと合わせた 16 段の限りは測っていない。
        if depth.saturating_add(self.subroutines.branches()) >= MOST_IFS && (self.looping() || self.subroutines.section.is_some()) {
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
            Some(Flow::Repeat | Flow::Counted) | None => (0x382, "'else' instruction does not match up to an 'if'. Aborting shader validation. "),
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
}

/// 繰り返しの中の繰り返し (呼び出し先を含む) の誤り。
fn nested_loop() -> Step {
    let text = "Compiled code results in loop nesting depth that exceeds limit of 1 for target (vs_2_0). ".to_owned();
    Step::Stop(Fault::limit(Place::Instruction, 0x35E, text))
}

/// 分岐の条件の語 `word` の答え。条件の語の形でないか、測っていない修飾なら `None`。
///
/// # 契約
/// - 拒む: レジスタの語でないか、符号の逆転と ! の他の修飾なら `None`
/// - 後: 真偽の定数なら番号の範囲、符号の逆転、入れ替えの順の誤り。他は `other` @test(sake::guests d3d9flow::the_default_host_matches_windows)
pub(in super::super) fn boolean_condition(word: u32, range: fn(u32) -> Vec<Fault>, instruction: &str, mixed: Fault, other: Fault) -> Option<Step> {
    let register = Register::from_word(word).filter(|_| word & 0x8000_E000 == 0x8000_0000)?;
    if register.file != File::Boolean {
        return Some(Step::Go(vec![other]));
    }
    let range = if register.index > 15 { range(register.index) } else { Vec::new() };
    let negate = match word >> 24 & 0xF {
        0 | 0xD => Vec::new(),
        1 => vec![Fault::new(0x2B6, format!("Cannot use negate on source parameter(s) to {instruction} instruction."))],
        _ => return None,
    };
    let mixed = if word >> 16 & 0xFF == 0xE4 { Vec::new() } else { vec![mixed] };
    Some(Step::gather(vec![range, negate, mixed]))
}

/// loop の二つの元の誤り。
///
/// # 契約
/// - 拒む: レジスタの語でないか、測っていない書き方か、誤りが重なる番号なら `None`
/// - 後: 一つ目が aL でないか、二つ目が整数の定数でないか、番号が範囲の外ならその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
pub(in super::super) fn loop_faults(counter: u32, word: u32) -> Option<Vec<Fault>> {
    // aL を二つ目に書いた形は、整数の定数でない元 (loop_swapped)。
    let integer = if word == LOOP_COUNTER {
        None
    } else {
        let source = Source::from_word(word).filter(|source| source.straight() && !source.relative && !source.negated)?;
        (source.register.file == File::Integer).then_some(source.register.index)
    };
    let mut faults = Vec::new();
    if counter != LOOP_COUNTER {
        faults.push(Fault::new(0x39C, "loop requires first parameter to be loop counter (aL). ".to_owned()));
    }
    match integer {
        None => faults.push(Fault::new(0x3A8, "loop requires second parameter to be integer constant register (i#). ".to_owned())),
        Some(index) if index > 15 && faults.is_empty() => faults = second_out_of_range(index),
        Some(index) if index > 15 => return None,
        Some(_) => {}
    }
    Some(faults)
}

/// rep の元の整数の定数の番号。
///
/// # 契約
/// - 拒む: 修飾も入れ替えも無い i# でなければ `None`
/// - 後: 番号 @test(sake::guests d3d9rule::the_default_host_matches_windows)
pub(in super::super) fn repeat_count(word: u32) -> Option<u32> {
    let source = Source::from_word(word).filter(|source| source.register.file == File::Integer && source.straight() && !source.relative && !source.negated)?;
    Some(source.register.index)
}

/// if b# の条件の語の答え。`other` は真偽の定数でないときの誤り。
///
/// # 契約
/// - 拒む: [`boolean_condition`] が拒むなら `None`
/// - 後: [`boolean_condition`] の答え @test(sake::guests d3d9flow::the_default_host_matches_windows)
pub(in super::super) fn if_condition(word: u32, other: Fault) -> Option<Step> {
    let mixed = Fault::new(0x3BA, "Const bool (b#) parameter to if instruction must specify default swizzle (.xyzw, or none specified.) ".to_owned());
    boolean_condition(word, |index| out_of_range(index, 15), "if", mixed, other)
}
