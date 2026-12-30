//! SysTreeView32 の項目の木 (Windows 実機 guest/treeview.golden、docs/measured/comctl32.md)。
//!
//! 項目は番号 [`ItemId`] で名指し、親の子の並びで順を持つ。状態のビット (選び・展開) と選びの移りは、知らせの順を持つ
//! [`flow`] だけが変える。

use sake_ordered::BTreeMap;
use sake_num::OrAbsent as _;
use sake_save::Save;

pub mod flow;
pub mod control;
pub mod keys;
pub mod metrics;
pub mod paint;
mod order;
pub mod wire;
#[cfg(test)]
mod tests;

/// 項目の番号 (ゲストの HTREEITEM)。0 は使わない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Save)]
pub struct ItemId(pub u32);

/// 項目の名前。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Text {
    /// 持っている名前のバイト。
    Held(Vec<u8>),
    /// 親に問う (LPSTR_TEXTCALLBACK)。
    Asked,
}

/// 子の有る無しの申告 (TVITEM の cChildren)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Declared {
    /// 0: 実際の子だけを数える。
    #[default]
    Counted,
    /// 1: 子が無くても開く知らせを出す。
    Yes,
    /// 親に問う (I_CHILDRENCALLBACK)。
    Asked,
}

/// 項目の状態のビット TVIS_SELECTED。
pub const SELECTED: u32 = 0x0002;
/// TVIS_DROPHILITED。
pub const DROPHILITED: u32 = 0x0008;
/// TVIS_EXPANDED。
pub const EXPANDED: u32 = 0x0020;
/// TVIS_EXPANDEDONCE。
pub const EXPANDEDONCE: u32 = 0x0040;

/// 足す項目の中身。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Content {
    /// 名前。
    pub text: Text,
    /// 画像の番号。
    pub image: i32,
    /// 選んだときの画像の番号。
    pub selected_image: i32,
    /// 子の申告。
    pub children: Declared,
    /// アプリの値 (lParam)。
    pub param: u32,
    /// 名前の欄の幅 (書体で測った文字の幅と余白)。名前を問う項目は 0。
    pub width: i32,
}

/// 木の中の一つの項目。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Node {
    /// 中身。
    pub content: Content,
    /// 親 (根の項目は `None`)。
    parent: Option<ItemId>,
    /// 子の並び。
    children: Vec<ItemId>,
    /// 状態のビット。
    state: u32,
}

impl Node {
    /// # 契約
    /// - 後: 状態のビット @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub const fn state(&self) -> u32 {
        self.state
    }

    /// # 契約
    /// - 後: 親 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub const fn parent(&self) -> Option<ItemId> {
        self.parent
    }

    /// # 契約
    /// - 後: 子の並び @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn children(&self) -> &[ItemId] {
        &self.children
    }
}

/// 足す位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// 先頭 (TVI_FIRST)。
    First,
    /// 末尾 (TVI_LAST)。
    Last,
    /// 名前の順で最初に大きい兄弟の前 (TVI_SORT)。
    Sorted,
    /// この兄弟の後ろ。
    Item(ItemId),
}

/// 足せない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 親か後ろに足す兄弟が無い。
    NoItem,
    /// 後ろに足す項目が、その親の子でない (Windows で測っていない)。
    NotSibling,
    /// 名前の順を測っていない文字を持つ名前がある。
    UnmeasuredOrder,
    /// 番号が尽きた。
    Exhausted,
}

/// 項目の木。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Tree {
    /// 番号ごとの項目。
    nodes: BTreeMap<ItemId, Node>,
    /// 根の項目の並び。
    roots: Vec<ItemId>,
    /// 選んでいる項目。
    caret: Option<ItemId>,
    /// 落とし先として示している項目。
    drop: Option<ItemId>,
    /// 一番上に見える行の番号。
    top: usize,
    /// 寸法。
    pub metrics: metrics::Metrics,
    /// 最後に振った番号の数。
    issued: u32,
}

impl Tree {
    /// # 契約
    /// - 後: その番号の項目 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn node(&self, item: ItemId) -> Option<&Node> {
        self.nodes.get(&item)
    }

    /// 項目の中身 (状態と親子は変えられない)。
    ///
    /// # 契約
    /// - 後: その番号の項目の中身 @test(tests::random_operations_keep_the_tree_consistent)
    pub fn content_mut(&mut self, item: ItemId) -> Option<&mut Content> {
        self.nodes.get_mut(&item).map(|node| &mut node.content)
    }

    /// # 契約
    /// - 後: 名前の欄の幅。無い項目は 0 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn text_width(&self, item: ItemId) -> i32 {
        self.node(item).map(|node| node.content.width).absent(sake_num::Absent::NotFound, 0)
    }

    /// # 契約
    /// - 後: 一番上に見える行の番号 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub const fn top(&self) -> usize {
        self.top
    }

    /// # 契約
    /// - 後: 項目の数 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn count(&self) -> usize {
        self.nodes.len()
    }

    /// # 契約
    /// - 後: 根の項目の並び @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub fn roots(&self) -> &[ItemId] {
        &self.roots
    }

    /// # 契約
    /// - 後: 選んでいる項目 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub const fn caret(&self) -> Option<ItemId> {
        self.caret
    }

    /// # 契約
    /// - 後: 落とし先の項目 @test(tests::random_operations_keep_the_tree_consistent)
    #[must_use]
    pub const fn drop_target(&self) -> Option<ItemId> {
        self.drop
    }

    /// 親 `parent` (`None` は根) の子の並び。
    fn siblings(&self, parent: Option<ItemId>) -> Option<&[ItemId]> {
        match parent {
            None => Some(&self.roots),
            Some(parent) => self.nodes.get(&parent).map(|node| node.children.as_slice()),
        }
    }

    /// 親 `parent` の子の並び `after` の位置に項目を足す。
    ///
    /// # 契約
    /// - 拒む: 親や兄弟が無い、兄弟でない、順を測っていない名前、尽きた番号は [`Refusal`]
    /// - 後: 足した項目の番号 (状態は 0) @test(tests::random_operations_keep_the_tree_consistent) @test(tests::insert_positions_follow_the_record)
    pub fn insert(&mut self, parent: Option<ItemId>, after: After, content: Content) -> Result<ItemId, Refusal> {
        let siblings = self.siblings(parent).ok_or(Refusal::NoItem)?;
        let at = match after {
            After::First => 0,
            After::Last => siblings.len(),
            After::Sorted => self.sorted_place(siblings, &content.text)?,
            After::Item(sibling) => {
                if !self.nodes.contains_key(&sibling) {
                    return Err(Refusal::NoItem);
                }
                let at = siblings.iter().position(|other| *other == sibling).ok_or(Refusal::NotSibling)?;
                at.saturating_add(1)
            }
        };
        self.issued = self.issued.checked_add(1).ok_or(Refusal::Exhausted)?;
        let item = ItemId(self.issued);
        self.nodes.insert(item, Node { content, parent, children: Vec::new(), state: 0 });
        match parent.and_then(|parent| self.nodes.get_mut(&parent)) {
            Some(node) => place(&mut node.children, at, item),
            None => place(&mut self.roots, at, item),
        }
        Ok(item)
    }

    /// 項目を親の並びから外して消す (子は先に消してあること)。
    fn detach(&mut self, item: ItemId) {
        let Some(node) = self.nodes.remove(&item) else {
            return;
        };
        match node.parent.and_then(|parent| self.nodes.get_mut(&parent)) {
            Some(parent) => parent.children.retain(|other| *other != item),
            None => self.roots.retain(|other| *other != item),
        }
        if self.caret == Some(item) {
            self.caret = None;
        }
        if self.drop == Some(item) {
            self.drop = None;
        }
    }

    /// 状態のビット `bits` を立てる (`on`) か下ろす。
    fn mark(&mut self, item: ItemId, bits: u32, on: bool) {
        if let Some(node) = self.nodes.get_mut(&item) {
            node.state = if on { node.state | bits } else { node.state & !bits };
        }
    }

    /// 選びを `item` へ移す。
    fn move_caret(&mut self, item: Option<ItemId>) {
        if let Some(old) = self.caret {
            self.mark(old, SELECTED, false);
        }
        self.caret = item.filter(|item| self.nodes.contains_key(item));
        if let Some(new) = self.caret {
            self.mark(new, SELECTED, true);
        }
    }

    /// 落とし先を `item` へ移す。
    ///
    /// # 契約
    /// - 後: 前の落とし先の印が下り、`item` に印が立つ @test(tests::random_operations_keep_the_tree_consistent)
    pub fn aim(&mut self, item: Option<ItemId>) {
        if let Some(old) = self.drop {
            self.mark(old, DROPHILITED, false);
        }
        self.drop = item.filter(|item| self.nodes.contains_key(item));
        if let Some(new) = self.drop {
            self.mark(new, DROPHILITED, true);
        }
    }
}

/// 並びの `at` 番目 (並びより後ろなら末尾) に足す。
fn place(list: &mut Vec<ItemId>, at: usize, item: ItemId) {
    let at = at.min(list.len());
    list.insert(at, item);
}
