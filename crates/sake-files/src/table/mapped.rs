//! 対応づけの持つ、開いたもの。記述子を閉じても、対応づけがある間は開いたまま (Linux の VMA はファイルを持つ)。

use sake_ordered::{BTreeMap, BTreeSet};

use crate::{Answer, Failure};

use super::{Access, Description, Opened, Table, Target};

/// 対応づけの番号と、その持つ開いたもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mappings {
    held: BTreeMap<u32, u64>,
    next: u32,
    /// 前に放してから、新しく持ったものがある (置けずに終わった対応づけは、ここからしか分からない)。
    fresh: bool,
}

impl Mappings {
    /// 何も持っていない。
    pub(super) const fn empty() -> Mappings {
        Mappings { held: BTreeMap::new(), next: 0, fresh: false }
    }
}

impl Table {
    /// 開いたもの `description` を対応づけに持たせ、その番号を返す。持たせてあれば、前の番号。
    pub(crate) fn map(&mut self, description: u64) -> Answer<u32> {
        for (&number, &held) in &self.mappings.held {
            if held == description {
                self.mappings.fresh = true;
                return Ok(number);
            }
        }
        let held = self.descriptions.get_mut(&description).ok_or(Failure::Broken("対応づけるものが無い"))?;
        held.holders = held.holders.checked_add(1).ok_or(Failure::Broken("対応づけの数が多すぎる"))?;
        self.number(description)
    }

    /// 記述子を持たずに `target` を読むために開き、対応づけに持たせる (実行ファイル)。開いたものの番号と、対応づけの番号。
    pub(crate) fn map_unnamed(&mut self, target: Target, opened: Opened) -> Answer<(u64, u32)> {
        let description = self.fresh()?;
        self.descriptions.insert(description, Description { target, offset: 0, opened, holders: 1 });
        Ok((description, self.number(description)?))
    }

    fn number(&mut self, description: u64) -> Answer<u32> {
        let number = self.mappings.next;
        self.mappings.next = number.checked_add(1).ok_or(Failure::Broken("写したファイルが多すぎる"))?;
        self.mappings.held.insert(number, description);
        self.mappings.fresh = true;
        Ok(number)
    }

    /// 対応づけの番号の持つ、開いたもの。
    pub(crate) fn mapping(&self, number: u32) -> Answer<u64> {
        self.mappings.held.get(&number).copied().ok_or(Failure::Broken("覚えの無いファイル"))
    }

    /// 対応づけの持つ、開いたものの数。
    pub(super) fn mappings_of(&self, description: u64) -> usize {
        let mut count = 0_usize;
        for &held in self.mappings.held.values() {
            if held == description {
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// 新しく持たせた対応づけがあるか。
    pub(crate) const fn has_fresh_mappings(&self) -> bool {
        self.mappings.fresh
    }

    /// `live` に無い番号の対応づけを手放し、開いたものの無くなったものを返す。
    pub(crate) fn unmap_except(&mut self, live: &BTreeSet<u32>) -> Answer<Vec<(u64, Target, Access)>> {
        self.mappings.fresh = false;
        let mut dead = Vec::new();
        for (&number, &description) in &self.mappings.held {
            if !live.contains(&number) {
                dead.push((number, description));
            }
        }
        let mut ended = Vec::new();
        for (number, description) in dead {
            self.mappings.held.remove(&number);
            ended.extend(self.drop_holder(description)?);
        }
        Ok(ended)
    }
}
