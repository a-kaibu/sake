//! vs_3_0 の繰り返しと分岐の入れ子、呼び出し先の覚え (Windows 実機 guest/d3d9sm3flow.golden)。

use sake_save::Save;

use super::super::{Fault, Place};

/// 繰り返し (rep と loop) の入れ子の限り。
const MOST_LOOPS: usize = 4;
/// 呼び出しの入れ子の限り。
const MOST_CALLS: usize = 4;
/// 静的な分岐と動的な分岐のそれぞれの入れ子の限り。
const MOST_IFS: usize = 24;

/// l# でない番号の label の始めた呼び出し先。
pub(super) const UNNAMED: u32 = u32::MAX;

/// 開いている繰り返しか分岐。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Block {
    /// rep。
    Repeat,
    /// loop。
    Counted,
    /// if。`dynamic` なら p0 か比較の条件、`other` なら else の後。
    Branch {
        /// 条件が実行で決まるか。
        dynamic: bool,
        /// else の後か。
        other: bool,
    },
}

/// 一つの呼び出し先の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Label {
    number: u32,
    defined: bool,
    called: bool,
    /// 呼び出しの深さ。
    depth: usize,
    /// 呼び出した所の繰り返しの深さの一番深いもの。
    loops: usize,
    /// 呼び出した所の静的な分岐の深さの一番深いもの。
    fixed: usize,
    /// 呼び出した所の動的な分岐の深さの一番深いもの。
    dynamic: usize,
    /// loop の中からの呼び出しがあるか。
    inside: bool,
    /// loop の外からの呼び出しがあるか。
    outside: bool,
}

/// 流れの覚え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Blocks {
    open: Vec<Block>,
    labels: Vec<Label>,
    /// 今の呼び出し先の番号 (本体なら無い)。
    section: Option<u32>,
    /// ret の直後か。
    returned: bool,
}

/// 流れの命令の答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Moved {
    /// 合う。
    Done,
    /// 誤りを報告して検査をやめる。
    Stop(Fault),
    /// 測っていない。
    Unmeasured,
}

fn stop(id: u32, text: &str) -> Moved {
    Moved::Stop(Fault::new(id, text.to_owned()))
}

fn too_deep(id: u32, what: &str, most: usize) -> Moved {
    let text = format!("Compiled code results in {what} depth that exceeds limit of {most} for target (vs_3_0). ");
    Moved::Stop(Fault::limit(Place::Instruction, id, text))
}

impl Blocks {
    /// まだ何も開いていない覚え。
    ///
    /// # 契約
    /// - 後: 本体の中で、何も開いていない @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) const fn new() -> Blocks {
        Blocks { open: Vec::new(), labels: Vec::new(), section: None, returned: false }
    }

    /// ret の直後か。
    pub(super) const fn returned(&self) -> bool {
        self.returned
    }

    fn current(&self) -> Option<&Label> {
        let number = self.section?;
        self.labels.iter().find(|label| label.number == number)
    }

    fn loops(&self) -> usize {
        let mut count = self.current().map_or(0, |label| label.loops);
        for block in &self.open {
            if matches!(block, Block::Repeat | Block::Counted) {
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// 今の呼び出し先の呼び出した所の分岐の深さと、ここで開いた分岐の数。
    fn ifs(&self, wanted: bool) -> (usize, usize) {
        let held = self.current().map_or(0, |label| if wanted { label.dynamic } else { label.fixed });
        let mut count = 0_usize;
        for block in &self.open {
            if matches!(block, Block::Branch { dynamic, .. } if *dynamic == wanted) {
                count = count.saturating_add(1);
            }
        }
        (held, count)
    }

    /// 繰り返しを開く。
    ///
    /// # 契約
    /// - 後: 呼び出した所と合わせて四段を超えればやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn repeat(&mut self, block: Block) -> Moved {
        if self.loops() >= MOST_LOOPS {
            return too_deep(0x36A, "loop nesting", MOST_LOOPS);
        }
        self.open.push(block);
        Moved::Done
    }

    /// 分岐を開く。
    ///
    /// # 契約
    /// - 拒む: 呼び出した所の分岐と合わせて限りを超えれば (測っていないので) `Unmeasured`
    /// - 後: 24 段を超えればやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn branch(&mut self, dynamic: bool) -> Moved {
        let (held, count) = self.ifs(dynamic);
        if held.saturating_add(count) >= MOST_IFS {
            if held > 0 {
                return Moved::Unmeasured;
            }
            let what = if dynamic { "dynamic 'if'/'endif' nesting" } else { "static 'if'/'endif' nesting" };
            return too_deep(if dynamic { 0x18C } else { 0x36D }, what, MOST_IFS);
        }
        self.open.push(Block::Branch { dynamic, other: false });
        Moved::Done
    }

    /// else。
    ///
    /// # 契約
    /// - 後: 一番内側が else の前の if でなければやめるか、測っていない @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn otherwise(&mut self) -> Moved {
        match self.open.last_mut() {
            Some(Block::Branch { other, .. }) if !*other => {
                *other = true;
                Moved::Done
            }
            Some(Block::Branch { .. }) => Moved::Unmeasured,
            Some(Block::Repeat | Block::Counted) | None => stop(0x385, "'else' instruction does not match up to an 'if'. Aborting shader validation. "),
        }
    }

    /// endif・endrep・endloop。
    ///
    /// # 契約
    /// - 後: 一番内側が対でなければやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn end_branch(&mut self) -> Moved {
        if matches!(self.open.last(), Some(Block::Branch { .. })) {
            self.open.pop();
            return Moved::Done;
        }
        stop(0x34A, "'endif' instruction does not match up to an 'if' or 'else'. Aborting shader validation. ")
    }

    /// endrep か endloop で `block` を閉じる。
    ///
    /// # 契約
    /// - 後: 一番内側が `block` でなければやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn end_repeat(&mut self, block: Block) -> Moved {
        if self.open.last() == Some(&block) {
            self.open.pop();
            return Moved::Done;
        }
        if block == Block::Repeat {
            stop(0x347, "'endrep' instruction does not match up to a 'rep'. Aborting shader validation. ")
        } else {
            stop(0x340, "'endloop' instruction does not match up to an 'loop'. Aborting shader validation. ")
        }
    }

    /// 繰り返しの中か (break の置ける所)。
    pub(super) fn breakable(&self) -> bool {
        self.open.iter().any(|block| matches!(block, Block::Repeat | Block::Counted))
    }

    /// aL を読み書きできるか。
    ///
    /// # 契約
    /// - 拒む: 呼び出し先に loop の中と外の呼び出しがあるか、loop の外からだけ呼ぶ呼び出し先なら (測っていないので) `None`
    /// - 後: loop の中か、loop の中からだけ呼ぶ呼び出し先なら真 @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn counting(&self) -> Option<bool> {
        if self.open.contains(&Block::Counted) {
            return Some(true);
        }
        match self.current() {
            None => self.section.is_none().then_some(false),
            Some(label) => (label.inside && !label.outside).then_some(true),
        }
    }

    /// 番号 `number` を呼ぶ。
    ///
    /// # 契約
    /// - 後: 前の番号を呼ぶか、四段を超えればやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn call(&mut self, number: u32) -> Moved {
        let (depth, loops) = (self.current().map_or(0, |label| label.depth).saturating_add(1), self.loops());
        let ((held, count), (moving, moved)) = (self.ifs(false), self.ifs(true));
        let inside = self.open.contains(&Block::Counted) || self.current().is_some_and(|label| label.inside);
        let outside = !self.open.contains(&Block::Counted) && self.current().is_none_or(|label| label.outside);
        if self.labels.iter().any(|label| label.number == number && label.defined) {
            let text = format!("Cannot call subroutine label defined earlier in shader (label #{number} in this case).  Subroutine call must reference label defined later in shader. Aborting shader validation. ");
            return Moved::Stop(Fault::new(0x33A, text));
        }
        if depth > MOST_CALLS {
            return too_deep(0x368, "subroutine call nesting", MOST_CALLS);
        }
        let label = self.label_of(number);
        let Some(label) = label else {
            return Moved::Unmeasured;
        };
        label.called = true;
        label.depth = label.depth.max(depth);
        label.loops = label.loops.max(loops);
        label.fixed = label.fixed.max(held.saturating_add(count));
        label.dynamic = label.dynamic.max(moving.saturating_add(moved));
        label.inside |= inside;
        label.outside |= outside;
        Moved::Done
    }

    fn label_of(&mut self, number: u32) -> Option<&mut Label> {
        if !self.labels.iter().any(|label| label.number == number) {
            self.labels.push(Label { number, defined: false, called: false, depth: 0, loops: 0, fixed: 0, dynamic: 0, inside: false, outside: false });
        }
        self.labels.iter_mut().find(|label| label.number == number)
    }

    /// 呼び出し先 `number` を始める。
    ///
    /// # 契約
    /// - 拒む: 二度目の番号なら (測っていないので) `Unmeasured`
    /// - 後: ret の直後でなければやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn start(&mut self, number: u32) -> Moved {
        if !self.returned {
            return stop(0x330, "'label' is only permitted directly after a 'ret' instruction. Aborting shader validation. ");
        }
        let Some(label) = self.label_of(number) else {
            return Moved::Unmeasured;
        };
        if label.defined {
            return Moved::Unmeasured;
        }
        label.defined = true;
        self.section = Some(number);
        self.returned = false;
        Moved::Done
    }

    /// ret。
    ///
    /// # 契約
    /// - 後: 繰り返しか分岐の中ならやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn ret(&mut self) -> Moved {
        if !self.open.is_empty() {
            return stop(0x343, "'ret' instruction not permitted from inside any flow control block. Aborting shader validation. ");
        }
        self.returned = true;
        Moved::Done
    }

    /// 終わりの、閉じていないものと呼び出し先の誤りを、決まりごとに返す。
    ///
    /// # 契約
    /// - 拒む: 閉じていない rep があるか、呼んで無い番号・呼ばない番号が二つ以上なら (測っていないので) `None`
    /// - 後: 閉じていない loop、閉じていない if、呼び出し先の誤り @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn unclosed(&self) -> Option<Vec<Vec<Fault>>> {
        if self.open.contains(&Block::Repeat) || (self.section == Some(UNNAMED) && !self.returned) {
            return None;
        }
        let shader = |id: u32, text: String| Fault::shader(id, text);
        let mut counted = Vec::new();
        if self.open.contains(&Block::Counted) {
            counted.push(shader(0x38D, "End of shader reached and 'loop' construct was not completed with a 'endloop'. ".to_owned()));
        }
        let mut branch = Vec::new();
        if self.open.iter().any(|block| matches!(block, Block::Branch { .. })) {
            branch.push(shader(0x38E, "End of shader reached and 'if' construct was not completed with 'else'/'endif'. ".to_owned()));
        }
        let mut calls = Vec::new();
        let (mut missing, mut unused) = (0_usize, 0_usize);
        for label in &self.labels {
            if !label.defined {
                missing = missing.saturating_add(1);
                calls.push(shader(0x376, format!("Subroutine with label #{} called, but never defined.", label.number)));
            }
        }
        for label in &self.labels {
            if !label.called && label.number != UNNAMED {
                unused = unused.saturating_add(1);
                calls.push(shader(0x379, format!("Subroutine label #{} never referenced.", label.number)));
            }
        }
        if self.section.is_some() && !self.returned {
            calls.push(shader(0x37C, "End of shader reached without 'ret' to terminate subroutine.".to_owned()));
        }
        (missing < 2 && unused < 2).then(|| vec![counted, branch, calls])
    }
}
