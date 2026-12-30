//! WM_KEYDOWN の動き (guest/treeview.golden の keys)。親に TVN_KEYDOWN を知らせた後に行う。

use super::flow::{Action, Flow, Fold, Unmeasured};
use super::metrics::Client;
use super::{Declared, EXPANDED, ItemId, Tree};

const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_TAB: u32 = 0x09;
const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_DELETE: u32 = 0x2E;
const VK_MULTIPLY: u32 = 0x6A;
const VK_ADD: u32 = 0x6B;
const VK_SUBTRACT: u32 = 0x6D;
const VK_F2: u32 = 0x71;

/// 押したキーと修飾キー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    /// 仮想キー。
    pub key: u32,
    /// Shift を押している。
    pub shift: bool,
    /// Ctrl を押している。
    pub control: bool,
}

impl Tree {
    /// キーの動きの手順。Ctrl の上下は送るだけで選ばない。
    ///
    /// # 契約
    /// - 拒む: 測っていないキーと組み合わせ (選びの無いときの左右と開閉、Ctrl の上下以外) は [`Unmeasured`]
    /// - 後: 選び・展開・送りの手順 @test(super::tests::keys_follow_the_record) @test(super::tests::random_operations_keep_the_tree_consistent)
    pub fn key(&mut self, stroke: Stroke, client: Client) -> Result<Flow, Unmeasured> {
        if stroke.control {
            return match stroke.key {
                VK_UP | VK_DOWN if !stroke.shift => {
                    self.line(stroke.key == VK_DOWN, client);
                    Ok(Flow::answered(0))
                }
                // 一番上を見せているときの Ctrl+Home は何も変えない (guest/treeview.golden の ctrl.home)。
                VK_HOME if !stroke.shift && self.top() == 0 => Ok(Flow::answered(0)),
                _ => Err(Unmeasured::Key),
            };
        }
        if stroke.shift && !matches!(stroke.key, VK_UP | VK_DOWN) {
            return Err(Unmeasured::Key);
        }
        let rows = self.rows();
        let caret = self.caret();
        let at = caret.and_then(|caret| rows.iter().position(|row| *row == caret));
        let last = rows.len().checked_sub(1);
        let page = self.page(client).saturating_sub(1).max(1);
        let target = match (stroke.key, at) {
            (VK_DOWN, Some(at)) => rows.get(at.saturating_add(1)).copied(),
            (VK_UP, Some(at)) => at.checked_sub(1).and_then(|at| rows.get(at).copied()),
            (VK_DOWN | VK_UP, None) | (VK_HOME, _) => rows.first().copied(),
            (VK_END, _) => rows.last().copied(),
            (VK_NEXT, Some(at)) => last.and_then(|last| rows.get(at.saturating_add(page).min(last)).copied()),
            (VK_PRIOR, Some(at)) => rows.get(at.saturating_sub(page)).copied(),
            (VK_RETURN, _) => return Ok(Tree::entered()),
            (VK_BACK, _) => caret.and_then(|caret| self.node(caret)?.parent()),
            (VK_LEFT | VK_RIGHT | VK_ADD | VK_SUBTRACT | VK_MULTIPLY, Some(_)) => return self.branch_key(stroke.key),
            // 選びが無いときの枝のキーと送りのキーは測っていない。
            (VK_LEFT | VK_RIGHT | VK_ADD | VK_SUBTRACT | VK_MULTIPLY | VK_NEXT | VK_PRIOR, None) => return Err(Unmeasured::Key),
            // 他のキーは何も変えない (guest/treemouse.golden の keys)。
            _ => None,
        };
        match target {
            Some(target) => self.select(Some(target), Action::Keyboard),
            None => Ok(Flow::answered(0)),
        }
    }

    /// 選んでいる項目の開け閉めにかかわるキー。
    fn branch_key(&self, key: u32) -> Result<Flow, Unmeasured> {
        let caret: ItemId = self.caret().ok_or(Unmeasured::Key)?;
        let node = self.node(caret).ok_or(Unmeasured::NoItem)?;
        let open = node.state() & EXPANDED != 0;
        let branch = !node.children().is_empty() || node.content.children != Declared::Counted;
        match key {
            VK_MULTIPLY => self.open_all(caret),
            VK_ADD if branch => self.fold(caret, Fold::Expand, Action::Keyboard),
            VK_RIGHT if branch && !open => self.fold(caret, Fold::Expand, Action::Keyboard),
            VK_RIGHT if branch => self.select(node.children().first().copied(), Action::Keyboard),
            VK_RIGHT => {
                let rows = self.rows();
                let at = rows.iter().position(|row| *row == caret).ok_or(Unmeasured::NoItem)?;
                match rows.get(at.saturating_add(1)) {
                    Some(next) => self.select(Some(*next), Action::Keyboard),
                    None => Ok(Flow::answered(0)),
                }
            }
            VK_SUBTRACT | VK_LEFT if open => self.fold(caret, Fold::Collapse, Action::Keyboard),
            VK_LEFT => match node.parent() {
                Some(parent) => self.select(Some(parent), Action::Keyboard),
                None => Ok(Flow::answered(0)),
            },
            _ => Ok(Flow::answered(0)),
        }
    }
}
