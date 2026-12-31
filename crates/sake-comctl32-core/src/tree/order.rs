//! 見える行の並び、兄弟と親の巡り、名前の順、消す順。

use super::{EXPANDED, ItemId, Refusal, Text, Tree};

impl Tree {
    /// 根から深さ優先で、展開した項目の子だけをたどった行の並び。
    ///
    /// # 契約
    /// - 後: 見える項目を上から順に @test(tests::rows_match_the_recursive_walk)
    #[must_use]
    pub fn rows(&self) -> Vec<ItemId> {
        let mut rows = Vec::new();
        let mut pending = Vec::new();
        stack(&mut pending, &self.roots);
        while let Some(item) = pending.pop() {
            rows.push(item);
            if let Some(node) = self.nodes.get(&item)
                && node.state & EXPANDED != 0
            {
                stack(&mut pending, &node.children);
            }
        }
        rows
    }

    /// 根の項目を 0 とする深さ。
    ///
    /// # 契約
    /// - 後: 親をたどる回数 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn level(&self, item: ItemId) -> usize {
        self.ancestors(item).len()
    }

    /// 親から根までの項目。
    ///
    /// # 契約
    /// - 後: 近い親から順に @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn ancestors(&self, item: ItemId) -> Vec<ItemId> {
        let mut found = Vec::new();
        let mut at = item;
        while let Some(parent) = self.nodes.get(&at).and_then(|node| node.parent) {
            found.push(parent);
            at = parent;
        }
        found
    }

    /// 次の兄弟 (`back` なら前の兄弟)。
    ///
    /// # 契約
    /// - 後: 隣の兄弟。端なら `None` @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn sibling(&self, item: ItemId, side: Side) -> Option<ItemId> {
        let siblings = self.siblings(self.nodes.get(&item)?.parent)?;
        let at = siblings.iter().position(|other| *other == item)?;
        let next = match side {
            Side::Next => at.checked_add(1)?,
            Side::Previous => at.checked_sub(1)?,
        };
        siblings.get(next).copied()
    }

    /// `item` とその子孫を、子を先にした順で並べる (消すときの順)。
    ///
    /// # 契約
    /// - 後: 子孫を深さ優先の帰りがけの順に、最後に `item` @test(tests::removal_order_is_children_first)
    #[must_use]
    pub fn postorder(&self, item: ItemId) -> Vec<ItemId> {
        let mut found = Vec::new();
        let mut pending = vec![item];
        while let Some(next) = pending.pop() {
            if let Some(node) = self.nodes.get(&next) {
                found.push(next);
                pending.extend(node.children.iter().copied());
            }
        }
        found.reverse();
        found
    }

    /// 名前の順で `text` より大きい最初の兄弟の位置。
    pub(super) fn sorted_place(&self, siblings: &[ItemId], text: &Text) -> Result<usize, Refusal> {
        let key = order_key(text)?;
        for (at, sibling) in siblings.iter().enumerate() {
            let Some(node) = self.nodes.get(sibling) else {
                return Err(Refusal::NoItem);
            };
            if order_key(&node.content.text)? > key {
                return Ok(at);
            }
        }
        Ok(siblings.len())
    }

    /// 親 `parent` の子を名前の順に並べ替える。子が無ければ偽。
    ///
    /// # 契約
    /// - 拒む: 無い親、順を測っていない名前は [`Refusal`]
    /// - 後: 子があれば名前の順 (同じ名前は元の順) で真 @test(tests::sorting_orders_by_name)
    pub fn sort(&mut self, parent: Option<ItemId>) -> Result<bool, Refusal> {
        let siblings = self.siblings(parent).ok_or(Refusal::NoItem)?;
        let mut keyed = Vec::new();
        for sibling in siblings {
            let Some(node) = self.nodes.get(sibling) else {
                return Err(Refusal::NoItem);
            };
            keyed.push((order_key(&node.content.text)?, *sibling));
        }
        if keyed.is_empty() {
            return Ok(false);
        }
        keyed.sort_by(|left, right| left.0.cmp(&right.0));
        let sorted: Vec<ItemId> = keyed.into_iter().map(|(_, item)| item).collect();
        match parent.and_then(|parent| self.nodes.get_mut(&parent)) {
            Some(node) => node.children = sorted,
            None => self.roots = sorted,
        }
        Ok(true)
    }
}

/// 後で先頭から取り出せるように、`items` を逆の順に積む。
pub(super) fn stack(pending: &mut Vec<ItemId>, items: &[ItemId]) {
    for item in items.iter().rev() {
        pending.push(*item);
    }
}

/// 兄弟の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 次。
    Next,
    /// 前。
    Previous,
}

/// 名前の順を比べる鍵。英数字と空白だけの名前は、大小の字を区別せずに文字の番号の順に並ぶ。他の文字は lstrcmpi の語の順で
/// 位置が変わるので、測っていない。
fn order_key(text: &Text) -> Result<Vec<u8>, Refusal> {
    match text {
        Text::Held(bytes) if bytes.iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b' ') => Ok(bytes.to_ascii_lowercase()),
        Text::Held(_) | Text::Asked => Err(Refusal::UnmeasuredOrder),
    }
}

/// 並びの `at` 番目 (並びより後ろなら末尾) に足す。
pub(super) fn place(list: &mut Vec<ItemId>, at: usize, item: ItemId) {
    let at = at.min(list.len());
    list.insert(at, item);
}
