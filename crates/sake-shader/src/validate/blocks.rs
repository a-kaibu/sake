//! vs_3_0 の繰り返しと分岐の入れ子、呼び出し先の覚え (Windows 実機 guest/d3d9sm3flow.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::{Dialect, Fault, Place};
mod dynamic;
mod labels;
use dynamic::Looping;
use labels::Label;

/// 繰り返し (rep と loop) の入れ子の限り。
const MOST_LOOPS: usize = 4;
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

/// 流れの覚え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Blocks {
    pub(super) dialect: Dialect,
    pub(super) open: Vec<Block>,
    pub(super) labels: Vec<Label>,
    /// 今の呼び出し先の番号 (本体なら無い)。
    pub(super) section: Option<u32>,
    /// ret の直後か。
    pub(super) returned: bool,
    /// 開いている繰り返し。
    pub(super) loops_open: Vec<Looping>,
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

pub(super) fn stop(id: u32, text: &str) -> Moved {
    Moved::Stop(Fault::new(id, text.to_owned()))
}

pub(super) fn too_deep(dialect: Dialect, ids: [u32; 4], what: &str, most: usize) -> Moved {
    let (id, target) = (dialect.pick(ids), dialect.target());
    let text = format!("Compiled code results in {what} depth that exceeds limit of {most} for target ({target}). ");
    Moved::Stop(Fault::limit(Place::Instruction, id, text))
}

impl Blocks {
    /// まだ何も開いていない覚え。
    ///
    /// # 契約
    /// - 後: 本体の中で、何も開いていない @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) const fn new(dialect: Dialect) -> Blocks {
        Blocks { dialect, open: Vec::new(), labels: Vec::new(), section: None, returned: false, loops_open: Vec::new() }
    }

    /// ret の直後か。
    pub(super) const fn returned(&self) -> bool {
        self.returned
    }

    pub(super) fn current(&self) -> Option<&Label> {
        let number = self.section?;
        self.labels.iter().find(|label| label.number == number)
    }

    pub(super) fn loops(&self) -> usize {
        let mut count = self.current().map(|label| label.loops).absent(Absent::Omitted, 0);
        for block in &self.open {
            if matches!(block, Block::Repeat | Block::Counted) {
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// 今の呼び出し先の呼び出した所の分岐の深さと、ここで開いた分岐の数。
    pub(super) fn ifs(&self, wanted: bool) -> (usize, usize) {
        let held = self.current().map(|label| if wanted { label.dynamic } else { label.fixed }).absent(Absent::Omitted, 0);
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
            return too_deep(self.dialect, [0x36A, 0x354, 0x35E, 0x34C], "loop nesting", MOST_LOOPS);
        }
        self.open.push(block);
        self.loops_open.push(Looping::default());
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
            let ids = if dynamic { [0x18C, 0x359, 0x366, 0x350] } else { [0x36D, 0x357, 0x363, 0x3FE] };
            return too_deep(self.dialect, ids, what, MOST_IFS);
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
            // 3.0 の二度目の else は測っていない。
            Some(Block::Branch { .. }) => match self.dialect {
                Dialect::Vertex3 | Dialect::Pixel3 => Moved::Unmeasured,
                Dialect::Vertex2x | Dialect::Pixel2x => stop(self.dialect.pick([0, 0, 0x383, 0x37D]), "'else' already used for current 'if' construct. Aborting shader validation. "),
            },
            Some(Block::Repeat | Block::Counted) | None => stop(self.dialect.pick([0x385, 0x37F, 0x382, 0x1FA]), "'else' instruction does not match up to an 'if'. Aborting shader validation. "),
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
        stop(self.dialect.pick([0x34A, 0x348, 0x349, 0x1F1]), "'endif' instruction does not match up to an 'if' or 'else'. Aborting shader validation. ")
    }

    /// endrep か endloop で `block` を閉じる。
    ///
    /// # 契約
    /// - 後: 一番内側が `block` でなければやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn end_repeat(&mut self, block: Block) -> Moved {
        if self.open.last() == Some(&block) {
            self.open.pop();
            self.loops_open.pop();
            return Moved::Done;
        }
        if block == Block::Repeat {
            stop(self.dialect.pick([0x347, 0x345, 0x346, 0x344]), "'endrep' instruction does not match up to a 'rep'. Aborting shader validation. ")
        } else {
            stop(self.dialect.pick([0x340, 0x1EE, 0x33F, 0x1EE]), "'endloop' instruction does not match up to an 'loop'. Aborting shader validation. ")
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

    /// 終わりの、閉じていないものと呼び出し先の誤りを、決まりごとに返す。
    ///
    /// # 契約
    /// - 拒む: 閉じていない rep があるか、呼んで無い番号・呼ばない番号が二つ以上なら (測っていないので) `None`
    /// - 後: 閉じていない loop、閉じていない if、呼び出し先の誤り @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(super) fn unclosed(&self) -> Option<Vec<Vec<Fault>>> {
        let repeating = self.open.contains(&Block::Repeat);
        if self.section == Some(UNNAMED) && !self.returned {
            return None;
        }
        let shader = |id: u32, text: String| Fault::shader(id, text);
        let mut counted = Vec::new();
        if repeating {
            // 3.0 の閉じていない rep は測っていない。
            let (id, text) = match self.dialect {
                Dialect::Vertex3 | Dialect::Pixel3 => return None,
                Dialect::Vertex2x => (0x38B, "End of shader reached and 'rep' construct was not completed with a 'endrep'. "),
                Dialect::Pixel2x => (0x1FB, "End of shader reached and rep construct was not completed with an endrep. "),
            };
            counted.push(shader(id, text.to_owned()));
        }
        if self.open.contains(&Block::Counted) {
            counted.push(shader(self.dialect.pick([0x38D, 0x389, 0x38B, 0x38B]), "End of shader reached and 'loop' construct was not completed with a 'endloop'. ".to_owned()));
        }
        let mut branch = Vec::new();
        if self.open.iter().any(|block| matches!(block, Block::Branch { .. })) {
            branch.push(shader(self.dialect.pick([0x38E, 0x38A, 0x38C, 0x388]), "End of shader reached and 'if' construct was not completed with 'else'/'endif'. ".to_owned()));
        }
        let mut calls = Vec::new();
        let (mut missing, mut unused) = (0_usize, 0_usize);
        for label in &self.labels {
            if !label.defined {
                missing = missing.saturating_add(1);
                calls.push(shader(self.dialect.pick([0x376, 0x374, 0x375, 0x1F7]), format!("Subroutine with label #{} called, but never defined.", label.number)));
            }
        }
        for label in &self.labels {
            if !label.called && label.number != UNNAMED {
                unused = unused.saturating_add(1);
                calls.push(shader(self.dialect.pick([0x379, 0x377, 0x378, 0x1F8]), format!("Subroutine label #{} never referenced.", label.number)));
            }
        }
        if self.section.is_some() && !self.returned {
            calls.push(shader(self.dialect.pick([0x37C, 0x37A, 0x37B, 0x1F9]), "End of shader reached without 'ret' to terminate subroutine.".to_owned()));
        }
        (missing < 2 && unused < 2).then(|| vec![counted, branch, calls])
    }
}
