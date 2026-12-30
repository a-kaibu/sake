//! 手順の組み立て。どの知らせをどの順で出すか (guest/treeview.golden)。

use super::super::order::Side;
use super::super::{Declared, EXPANDED, EXPANDEDONCE, ItemId, Tree};
use super::{Action, Flow, Fold, Notice, Step, Unmeasured};

/// 項目を開く知らせと変化。`tell` なら知らせる。
fn opening(steps: &mut Vec<Step>, item: ItemId, tell: bool) {
    if tell {
        steps.push(Step::Tell(Notice::Expanding(item, Fold::Expand)));
    }
    steps.push(Step::SetExpanded(item, Fold::Expand));
    if tell {
        steps.push(Step::Tell(Notice::Expanded(item, Fold::Expand)));
    }
    steps.push(Step::MarkOnce(item));
}

/// 消す知らせと削除。
fn removing(tree: &Tree, steps: &mut Vec<Step>, items: &[ItemId]) {
    for item in items {
        if tree.node(*item).is_some_and(|node| node.content.children == Declared::Asked) {
            steps.push(Step::Tell(Notice::AskChildren(*item)));
        }
        steps.push(Step::Tell(Notice::Deleting(*item)));
        steps.push(Step::Remove(*item));
    }
}

impl Tree {
    /// TVM_EXPAND と同じキーの展開と畳み。`Action::Message` は、一度開いた項目では知らせない。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方は [`Unmeasured`]
    /// - 後: 開くと子の無い項目は答え 0、開いている項目は答え 1 で知らせ無し。畳みは選びが中にあればその項目へ知らせ無しで移す
    ///   @test(super::super::tests::flows_follow_the_record)
    pub fn fold(&self, item: ItemId, fold: Fold, action: Action) -> Result<Flow, Unmeasured> {
        let node = self.node(item).ok_or(Unmeasured::NoItem)?;
        let open = node.state() & EXPANDED != 0;
        let tell = action == Action::Keyboard || node.state() & EXPANDEDONCE == 0;
        let mut steps = Vec::new();
        match fold {
            Fold::Expand if open => return Ok(Flow::answered(1)),
            Fold::Expand if node.children().is_empty() => {
                if node.content.children != Declared::Asked {
                    return Ok(Flow::answered(0));
                }
                steps.push(Step::Tell(Notice::AskChildren(item)));
                steps.push(Step::Tell(Notice::Expanding(item, Fold::Expand)));
                return Ok(Flow::from_steps(steps, 0));
            }
            Fold::Expand => opening(&mut steps, item, tell),
            Fold::Collapse if !open => return Err(Unmeasured::CollapseClosed),
            Fold::Collapse => {
                if tell {
                    steps.push(Step::Tell(Notice::Expanding(item, Fold::Collapse)));
                }
                if self.caret().is_some_and(|caret| self.ancestors(caret).contains(&item)) {
                    steps.push(Step::Move(Some(item)));
                }
                steps.push(Step::Unmark(item));
                if tell {
                    steps.push(Step::Tell(Notice::Expanded(item, Fold::Collapse)));
                }
                steps.push(Step::Settle);
            }
        }
        Ok(Flow::from_steps(steps, 1))
    }

    /// TVE_COLLAPSE | TVE_COLLAPSERESET。畳んで子を消し、開いたことを忘れる。
    ///
    /// # 契約
    /// - 拒む: 開いていない項目は [`Unmeasured::CollapseClosed`]
    /// - 後: 子孫を帰りがけの順に消し、展開の印を下ろして答え 1 @test(super::super::tests::flows_follow_the_record)
    pub fn reset(&self, item: ItemId) -> Result<Flow, Unmeasured> {
        let node = self.node(item).ok_or(Unmeasured::NoItem)?;
        if node.state() & EXPANDED == 0 {
            return Err(Unmeasured::CollapseClosed);
        }
        let mut steps = Vec::new();
        if self.caret().is_some_and(|caret| self.ancestors(caret).contains(&item)) {
            steps.push(Step::Move(Some(item)));
        }
        let mut below = self.postorder(item);
        below.pop();
        removing(self, &mut steps, &below);
        steps.push(Step::Forget(item));
        steps.push(Step::Settle);
        Ok(Flow::from_steps(steps, 1))
    }

    /// 開いた子を持つ子孫を、根に近い順に全て開く (テンキーの *)。
    ///
    /// # 契約
    /// - 拒む: 無い項目は [`Unmeasured::NoItem`]
    /// - 後: 子を持つ項目を行きがけの順に、知らせて開く @test(super::super::tests::flows_follow_the_record)
    pub fn open_all(&self, item: ItemId) -> Result<Flow, Unmeasured> {
        self.node(item).ok_or(Unmeasured::NoItem)?;
        let mut steps = Vec::new();
        let mut pending = vec![item];
        while let Some(next) = pending.pop() {
            let Some(node) = self.node(next) else {
                return Err(Unmeasured::NoItem);
            };
            if !node.children().is_empty() {
                opening(&mut steps, next, true);
                pending.extend(node.children().iter().rev().copied());
            }
        }
        Ok(Flow::from_steps(steps, 1))
    }

    /// 選びを移す。
    ///
    /// # 契約
    /// - 拒む: 畳んだ中の項目は [`Unmeasured::SelectHidden`]
    /// - 後: 同じ項目なら知らせ無しで答え 1。他は SELCHANGING、移し、SELCHANGED、見える所まで送る @test(super::super::tests::flows_follow_the_record)
    pub fn select(&self, item: Option<ItemId>, action: Action) -> Result<Flow, Unmeasured> {
        if let Some(item) = item {
            self.node(item).ok_or(Unmeasured::NoItem)?;
        }
        if item == self.caret() {
            return Ok(Flow::answered(1));
        }
        if item.is_some_and(|item| !self.rows().contains(&item)) {
            return Err(Unmeasured::SelectHidden);
        }
        let mut steps = vec![Step::Tell(Notice::Changing { new: item, action }), Step::Move(item), Step::Changed(self.caret(), action)];
        steps.extend(item.map(Step::Reveal));
        Ok(Flow::from_steps(steps, 1))
    }

    /// 項目と子孫を消す (`None` は全て)。
    ///
    /// # 契約
    /// - 拒む: 無い項目、選んでいて次の兄弟が無い項目は [`Unmeasured`]
    /// - 後: 帰りがけの順に知らせて消し、選びを消したなら次の兄弟を選ぶ (全てを消すときは選び直さない) @test(super::super::tests::flows_follow_the_record)
    pub fn delete(&self, item: Option<ItemId>) -> Result<Flow, Unmeasured> {
        let mut steps = Vec::new();
        let Some(item) = item else {
            let all: Vec<ItemId> = self.roots().iter().flat_map(|root| self.postorder(*root)).collect();
            removing(self, &mut steps, &all);
            steps.push(Step::Settle);
            return Ok(Flow::from_steps(steps, 1));
        };
        self.node(item).ok_or(Unmeasured::NoItem)?;
        let subtree = self.postorder(item);
        let chosen = self.caret().is_some_and(|caret| subtree.contains(&caret));
        let heir = self.sibling(item, Side::Next);
        if chosen && heir.is_none() {
            return Err(Unmeasured::DeleteLastSelected);
        }
        removing(self, &mut steps, &subtree);
        if chosen {
            steps.push(Step::Tell(Notice::Changing { new: heir, action: Action::Message }));
            steps.push(Step::Move(heir));
            steps.push(Step::Changed(None, Action::Message));
        }
        steps.push(Step::Settle);
        Ok(Flow::from_steps(steps, 1))
    }

    /// TVM_ENSUREVISIBLE。畳んだ親を根の側から開き、見える所まで送る。答えは送ったか。
    ///
    /// # 契約
    /// - 拒む: 無い項目は [`Unmeasured::NoItem`]
    /// - 後: 項目は見える行にある @test(super::super::tests::flows_follow_the_record) @test(super::super::tests::random_operations_keep_the_tree_consistent)
    pub fn ensure(&self, item: ItemId) -> Result<Flow, Unmeasured> {
        self.node(item).ok_or(Unmeasured::NoItem)?;
        let mut steps = Vec::new();
        for parent in self.ancestors(item).into_iter().rev() {
            let node = self.node(parent).ok_or(Unmeasured::NoItem)?;
            if node.state() & EXPANDED == 0 {
                opening(&mut steps, parent, node.state() & EXPANDEDONCE == 0);
            }
        }
        steps.push(Step::RevealAnswering(item));
        Ok(Flow::from_steps(steps, 0))
    }

    /// NM_RETURN だけを知らせる手順。
    ///
    /// # 契約
    /// - 後: 答え 0 @test(super::super::tests::keys_follow_the_record)
    #[must_use]
    pub fn entered() -> Flow {
        Flow::from_steps(vec![Step::Tell(Notice::Return)], 0)
    }
}
