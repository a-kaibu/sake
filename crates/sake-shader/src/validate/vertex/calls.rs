//! 呼び出し (call・callnz・label・ret) の検査 (Windows 実機 guest/d3d9flow.golden)。
//!
//! 呼び出し先は後ろに書き、深さは 1。呼び出し先の繰り返しと aL は、呼び出した所で決まる。

use sake_save::Save;

use super::conditions::boolean_condition;
use super::*;

/// 呼び出しと呼び出し先の覚え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Subroutines {
    /// 今の呼び出し先の番号 (本体なら無い)。
    pub(super) section: Option<u32>,
    /// ret の直後か。
    pub(super) returned: bool,
    /// label で始めた番号の集まり。
    defined: u32,
    /// 呼んだ番号の集まり。
    called: u32,
    /// 繰り返し (rep か loop) の中から呼んだ番号の集まり。
    looped: u32,
    /// loop の中から呼んだ番号の集まり。
    counted: u32,
    /// loop の外から呼んだ番号の集まり。
    uncounted: u32,
    /// 呼び出した所の分岐の深さの一番深いもの。
    branches: usize,
}

impl Subroutines {
    /// まだ呼び出しの無い覚え。
    ///
    /// # 契約
    /// - 後: 何も呼ばず、本体の中 @test(sake::guests d3d9flow::the_default_host_matches_windows)
    pub(super) const fn new() -> Self {
        Self { section: None, returned: false, defined: 0, called: 0, looped: 0, counted: 0, uncounted: 0, branches: 0 }
    }

    /// 今の呼び出し先の番号のビット。
    const fn current(&self) -> u32 {
        match self.section {
            Some(label) => 1 << label,
            None => 0,
        }
    }

    /// 今の呼び出し先が繰り返しの中から呼ばれるか。
    pub(super) const fn inside_loop(&self) -> bool {
        self.looped & self.current() != 0
    }

    /// 今の呼び出し先の呼び出した所の分岐の深さ。
    pub(super) const fn branches(&self) -> usize {
        if self.section.is_some() { self.branches } else { 0 }
    }

    /// 今の呼び出し先の呼び出しが全て loop の中か。
    ///
    /// # 契約
    /// - 拒む: loop の中と外の呼び出しが両方あれば `None`
    /// - 後: 呼び出し先で、呼び出しがあり全て loop の中なら真 @test(sake::guests d3d9flow::the_default_host_matches_windows)
    pub(super) const fn counted(&self) -> Option<bool> {
        let current = self.current();
        match (self.counted & current != 0, self.uncounted & current != 0) {
            (true, true) => None,
            (inside, _) => Some(inside),
        }
    }

    /// 呼んで無い番号と、呼ばない番号の誤り。
    ///
    /// # 契約
    /// - 後: 呼んだが始めない番号の誤り、始めたが呼ばない番号の誤りの順。同じ種類の番号が二つ以上なら番号の小さい順 @test(sake::guests d3d9flow::the_default_host_matches_windows)
    pub(super) fn unresolved(&self) -> Vec<Fault> {
        let mut faults = Vec::new();
        for label in 0..16_u32 {
            if (self.called & !self.defined) >> label & 1 != 0 {
                faults.push(Fault::shader(0x375, format!("Subroutine with label #{label} called, but never defined.")));
            }
        }
        for label in 0..16_u32 {
            if (self.defined & !self.called) >> label & 1 != 0 {
                faults.push(Fault::shader(0x378, format!("Subroutine label #{label} never referenced.")));
            }
        }
        if self.section.is_some() && !self.returned {
            faults.push(Fault::shader(0x37B, "End of shader reached without 'ret' to terminate subroutine.".to_owned()));
        }
        faults
    }
}

/// 番号の語 `word` の番号 (.xyzw の l#)。
const fn label_number(word: u32) -> Option<u32> {
    if word & 0xFFFF_F800 == 0xA0E4_1000 { Some(word & 0x7FF) } else { None }
}

impl Vertex {
    /// call l#。
    ///
    /// # 契約
    /// - 後: 前の番号を呼ぶか、呼び出し先の中ならやめ、番号が範囲の外ならその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn call(&mut self, operands: &[u32]) -> Step {
        let &[word] = operands else {
            return Step::Unmeasured;
        };
        let Some(label) = label_number(word) else {
            return Step::Unmeasured;
        };
        self.slots = self.slots.saturating_add(2);
        self.enter(label)
    }

    /// callnz l#, b#。
    ///
    /// # 契約
    /// - 後: [`Vertex::call`] の誤りか、条件が真偽の定数でないか、番号が範囲の外か、符号の逆転か、入れ替えがあればその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn call_if(&mut self, operands: &[u32]) -> Step {
        let &[word, condition] = operands else {
            return Step::Unmeasured;
        };
        let Some(label) = label_number(word) else {
            return Step::Unmeasured;
        };
        let other = Fault::new(0x396, "callnz requires second source parameter (the condition) to be boolean constant register (b#). ".to_owned());
        let mixed = Fault::new(0x3B6, "Parameter(s) for callnz instruction must specify default swizzle (.xyzw, or none specified.).  The exception is (on shader version > vs_2_0) if the condition is the predicate register, p0, in which case a replicate swizzle must be used in order to select a component. i.e. .x | .y | .z | .w (or rgba equivalent) ".to_owned());
        let Some(rules) = boolean_condition(condition, second_out_of_range, "callnz", mixed, other) else {
            return Step::Unmeasured;
        };
        self.slots = self.slots.saturating_add(3);
        // 呼び出しと条件の両方に誤りがある形の順は測っていない。
        let entered = self.enter(label);
        let none = Step::Go(Vec::new());
        if entered == none {
            rules
        } else if rules == none {
            entered
        } else {
            Step::Unmeasured
        }
    }

    /// 番号 `label` を呼ぶことを覚える。
    fn enter(&mut self, label: u32) -> Step {
        if label > 15 {
            return Step::Go(out_of_range(label, 15));
        }
        let bit = 1 << label;
        if self.subroutines.defined & bit != 0 {
            let text = format!("Cannot call subroutine label defined earlier in shader (label #{label} in this case).  Subroutine call must reference label defined later in shader. Aborting shader validation. ");
            return Step::Stop(Fault::new(0x339, text));
        }
        if self.subroutines.section.is_some() {
            let text = "Compiled code results in subroutine nesting depth that exceeds limit of 1 for target (vs_2_0). ".to_owned();
            return Step::Stop(Fault::limit(Place::Instruction, 0x35C, text));
        }
        let (looped, counted) = (self.looping(), self.open.contains(&Flow::Counted));
        let branches = self.ifs();
        let held = &mut self.subroutines;
        held.called |= bit;
        if looped {
            held.looped |= bit;
        }
        if counted {
            held.counted |= bit;
        } else {
            held.uncounted |= bit;
        }
        held.branches = held.branches.max(branches);
        Step::fits(true)
    }

    /// label l#。
    ///
    /// # 契約
    /// - 後: ret の直後でないか、二度目の番号ならやめ、番号が範囲の外ならその誤り @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn label(&mut self, operands: &[u32]) -> Step {
        let &[word] = operands else {
            return Step::Unmeasured;
        };
        let Some(label) = label_number(word) else {
            return Step::Unmeasured;
        };
        if !self.subroutines.returned {
            return Step::Stop(Fault::new(0x1F0, "'label' is only permitted directly after a 'ret' instruction. Aborting shader validation. ".to_owned()));
        }
        self.subroutines.returned = false;
        if label > 15 {
            self.subroutines.section = None;
            return Step::Go(out_of_range(label, 15));
        }
        if self.subroutines.defined >> label & 1 != 0 {
            let text = format!("Subroutine label number: {label} already defined earlier. Aborting shader validation.");
            return Step::Stop(Fault::new(0x336, text));
        }
        self.subroutines.defined |= 1 << label;
        self.subroutines.section = Some(label);
        Step::fits(true)
    }

    /// ret。
    ///
    /// # 契約
    /// - 後: 繰り返しか分岐の中ならやめる @test(sake::guests d3d9flow::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn ret(&mut self, operands: &[u32]) -> Step {
        if !operands.is_empty() {
            return Step::Unmeasured;
        }
        if !self.open.is_empty() {
            return Step::Stop(Fault::new(0x342, "'ret' instruction not permitted from inside any flow control block. Aborting shader validation. ".to_owned()));
        }
        self.subroutines.returned = true;
        self.slots = self.slots.saturating_add(1);
        Step::fits(true)
    }
}
