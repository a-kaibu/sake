//! vs_3_0 の呼び出しと呼び出し先 (Windows 実機 guest/d3d9sm3flow.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::super::{Dialect, Fault};
use super::{Block, Blocks, Moved, stop, too_deep};

/// 呼び出しの入れ子の限り。
const MOST_CALLS: usize = 4;

/// 一つの呼び出し先の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in super::super) struct Label {
    pub(super) number: u32,
    pub(super) defined: bool,
    pub(super) called: bool,
    /// 呼び出しの深さ。
    pub(super) depth: usize,
    /// 呼び出した所の繰り返しの深さの一番深いもの。
    pub(super) loops: usize,
    /// 呼び出した所の静的な分岐の深さの一番深いもの。
    pub(super) fixed: usize,
    /// 呼び出した所の動的な分岐の深さの一番深いもの。
    pub(super) dynamic: usize,
    /// loop の中からの呼び出しがあるか。
    pub(super) inside: bool,
    /// loop の外からの呼び出しがあるか。
    pub(super) outside: bool,
    /// 実行で決まる呼び出しがあるか。
    pub(super) varying: bool,
}

impl Blocks {
    /// 番号 `number` を呼ぶ。
    ///
    /// # 契約
    /// - 後: 前の番号を呼ぶか、四段を超えればやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(in super::super) fn call(&mut self, number: u32, dynamic: bool) -> Moved {
        let (depth, loops) = (self.current().map(|label| label.depth).absent(Absent::Omitted, 0).saturating_add(1), self.loops());
        let ((held, count), (moving, moved)) = (self.ifs(false), self.ifs(true));
        let inside = self.open.contains(&Block::Counted) || self.current().is_some_and(|label| label.inside);
        let outside = !self.open.contains(&Block::Counted) && self.current().is_none_or(|label| label.outside);
        if self.labels.iter().any(|label| label.number == number && label.defined) {
            let text = format!("Cannot call subroutine label defined earlier in shader (label #{number} in this case).  Subroutine call must reference label defined later in shader. Aborting shader validation. ");
            return Moved::Stop(Fault::new(self.dialect.pick([0x33A, 0x338, 0x339, 0x1EC]), text));
        }
        if depth > MOST_CALLS {
            let what = match self.dialect {
                Dialect::Vertex2x => "subroutine nesting",
                Dialect::Vertex3 | Dialect::Pixel3 | Dialect::Pixel2x => "subroutine call nesting",
            };
            return too_deep(self.dialect, [0x368, 0x352, 0x35C, 0x1F2], what, MOST_CALLS);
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
        self.called_from(number, dynamic);
        Moved::Done
    }

    fn label_of(&mut self, number: u32) -> Option<&mut Label> {
        if !self.labels.iter().any(|label| label.number == number) {
            self.labels.push(Label { number, defined: false, called: false, depth: 0, loops: 0, fixed: 0, dynamic: 0, inside: false, outside: false, varying: false });
        }
        self.labels.iter_mut().find(|label| label.number == number)
    }

    /// 呼び出し先 `number` を始める。
    ///
    /// # 契約
    /// - 拒む: 二度目の番号なら (測っていないので) `Unmeasured`
    /// - 後: ret の直後でなければやめる @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
    pub(in super::super) fn start(&mut self, number: u32) -> Moved {
        if !self.returned {
            return stop(self.dialect.pick([0x330, 0x32D, 0x1F0, 0x1E9]), "'label' is only permitted directly after a 'ret' instruction. Aborting shader validation. ");
        }
        let Some(label) = self.label_of(number) else {
            return Moved::Unmeasured;
        };
        if label.defined {
            // vs_2_x の他の版の二度目の番号は測っていない。
            return match self.dialect {
                Dialect::Vertex2x => Moved::Stop(Fault::new(0x336, format!("Subroutine label number: {number} already defined earlier. Aborting shader validation."))),
                Dialect::Vertex3 | Dialect::Pixel3 | Dialect::Pixel2x => Moved::Unmeasured,
            };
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
    pub(in super::super) fn ret(&mut self) -> Moved {
        if !self.open.is_empty() {
            return stop(self.dialect.pick([0x343, 0x341, 0x342, 0x1EF]), "'ret' instruction not permitted from inside any flow control block. Aborting shader validation. ");
        }
        self.returned = true;
        Moved::Done
    }
}
