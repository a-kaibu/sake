//! 展開・選び・削除の手順。親への知らせを一つ返しては、答えを受けて次へ進む (guest/treeview.golden の知らせの順)。

use sake_save::Save;

use super::metrics::Client;
use super::{EXPANDED, EXPANDEDONCE, ItemId, SELECTED, Tree};

mod build;

/// 知らせの action (TVC_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Action {
    /// メッセージから (TVC_UNKNOWN)。展開の知らせでは TVE_* の値を使う。
    Message,
    /// キーから (TVC_BYKEYBOARD)。
    Keyboard,
    /// マウスから (TVC_BYMOUSE)。
    Mouse,
    /// 選びの無い木が焦点を受けて、一番上の項目を選ぶ (action は 0x1000)。
    Focus,
}

/// 展開の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Fold {
    /// TVE_COLLAPSE。
    Collapse,
    /// TVE_EXPAND。
    Expand,
}

/// 親への知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notice {
    /// TVN_GETDISPINFO で子の有る無しを問う。
    AskChildren(ItemId),
    /// TVN_ITEMEXPANDING (0 でない答えは拒む)。
    Expanding(ItemId, Fold),
    /// TVN_ITEMEXPANDED。
    Expanded(ItemId, Fold),
    /// TVN_SELCHANGING (0 でない答えは拒む)。
    Changing {
        /// 移る先。
        new: Option<ItemId>,
        /// 移し方。
        action: Action,
    },
    /// TVN_SELCHANGED。
    Changed {
        /// 移る前。
        old: Option<ItemId>,
        /// 移し方。
        action: Action,
    },
    /// TVN_DELETEITEM。
    Deleting(ItemId),
    /// NM_RETURN。
    Return,
}

/// 手順の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Step {
    Tell(Notice),
    SetExpanded(ItemId, Fold),
    MarkOnce(ItemId),
    /// 選びは動かさず、項目の選びの印だけを下ろす。
    Deselect(ItemId),
    Move(Option<ItemId>),
    Changed(Option<ItemId>, Action),
    Forget(ItemId),
    Unmark(ItemId),
    Remove(ItemId),
    Reveal(ItemId),
    RevealAnswering(ItemId),
    RevealChildren(ItemId),
    Settle,
}

/// 測っていない使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 無い項目。
    NoItem,
    /// 測っていないキー。
    Key,
}

/// 進みかけの手順。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Flow {
    /// 残りの手順 (末尾から行う)。
    steps: Vec<Step>,
    /// メッセージの答え。
    answer: u32,
    /// 直前の知らせが拒める知らせか。
    vetoable: bool,
}

impl Flow {
    /// 答えだけの手順。
    ///
    /// # 契約
    /// - 後: 知らせ無しで `answer` @test(super::tests::flows_follow_the_record)
    #[must_use]
    pub const fn answered(answer: u32) -> Self {
        Self { steps: Vec::new(), answer, vetoable: false }
    }

    /// # 契約
    /// - 後: メッセージの答え @test(super::tests::flows_follow_the_record)
    #[must_use]
    pub const fn answer(&self) -> u32 {
        self.answer
    }

    fn from_steps(mut steps: Vec<Step>, answer: u32) -> Self {
        steps.reverse();
        Self { steps, answer, vetoable: false }
    }

    /// 直前の知らせの答え `reply` を受けて、次の知らせまで進む。`None` は終わり。
    ///
    /// # 契約
    /// - 後: 拒める知らせに 0 でない答えなら、残りを捨てて答えは 0 @test(super::tests::flows_follow_the_record) @test(super::tests::random_operations_keep_the_tree_consistent)
    pub fn advance(&mut self, tree: &mut Tree, client: Client, reply: u32) -> Option<Notice> {
        if core::mem::take(&mut self.vetoable) && reply != 0 {
            self.steps.clear();
            self.answer = 0;
        }
        while let Some(step) = self.steps.pop() {
            match step {
                Step::Tell(notice) => {
                    self.vetoable = matches!(notice, Notice::Expanding(..) | Notice::Changing { .. });
                    return Some(notice);
                }
                Step::SetExpanded(item, fold) => tree.mark(item, EXPANDED, fold == Fold::Expand),
                Step::MarkOnce(item) => tree.mark(item, EXPANDEDONCE, true),
                Step::Deselect(item) => tree.mark(item, SELECTED, false),
                Step::Move(to) => tree.move_caret(to),
                Step::Changed(old, action) => return Some(Notice::Changed { old, action }),
                Step::Forget(item) => tree.mark(item, EXPANDEDONCE | EXPANDED, false),
                Step::Unmark(item) => tree.mark(item, EXPANDED, false),
                Step::Remove(item) => tree.detach(item),
                Step::Reveal(item) => {
                    tree.reveal(item, client);
                }
                Step::RevealAnswering(item) => self.answer = u32::from(tree.reveal(item, client)),
                Step::RevealChildren(item) => {
                    tree.reveal_children(item, client);
                }
                Step::Settle => {
                    let top = tree.top;
                    tree.scroll_to(top, client);
                }
            }
        }
        None
    }
}

