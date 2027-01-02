//! 切り抜きの領域の操作。

use super::*;

impl Area {
    /// 限りの無い領域。
    #[must_use]
    pub fn everything() -> Area {
        Area::of(Block::EVERYTHING)
    }

    /// 画素の無い領域。
    #[must_use]
    pub const fn empty() -> Area {
        Area { blocks: Vec::new() }
    }

    /// 長方形一つの領域。
    #[must_use]
    pub fn of(block: Block) -> Area {
        Area { blocks: if block.is_empty() { Vec::new() } else { vec![block] } }
    }

    /// 重ならない長方形の並びの領域。
    pub(super) const fn disjoint(blocks: Vec<Block>) -> Area {
        Area { blocks }
    }

    /// 長方形の並び。
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// 画素の長方形 `block` のどれかの画素を含むか。
    ///
    /// # 契約
    /// - 後: 重なる長方形があれば true @proptest(sake_gdiplus_rules::clip::tests::an_area_is_reached_at_its_pixels)
    #[must_use]
    pub fn reaches(&self, block: Block) -> bool {
        self.blocks.iter().any(|held| !held.met(block).is_empty())
    }

    /// 画素が一つも無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// 限りの無い領域か。
    #[must_use]
    pub fn is_everything(&self) -> bool {
        self.blocks == [Block::EVERYTHING]
    }

    /// 画素の長方形 `block` が、一つの長方形に丸ごと入るか、どれとも重ならないか。どちらでもなければ
    /// 切り抜きの端が `block` を横切る。
    ///
    /// # 契約
    /// - 後: 上の条件の真偽 @proptest(sake_gdiplus_rules::clip::tests::a_block_is_whole_or_missed_only_when_uncut)
    #[must_use]
    pub fn leaves_whole(&self, block: Block) -> bool {
        self.blocks.iter().all(|held| held.met(block).is_empty()) || self.blocks.iter().any(|held| held.met(block) == block)
    }

    /// 全ての画素を含む最小の長方形。空なら無い。
    #[must_use]
    pub fn bounds(&self) -> Option<Block> {
        let mut blocks = self.blocks.iter().copied();
        let first = blocks.next()?;
        Some(blocks.fold(first, |all, block| Block {
            left: smaller(all.left, block.left),
            top: smaller(all.top, block.top),
            right: larger(all.right, block.right),
            bottom: larger(all.bottom, block.bottom),
        }))
    }

    /// 両方にある画素。
    ///
    /// # 契約
    /// - 後: 画素ごとの論理積 @test(sake_gdiplus_rules::clip::tests::every_combine_matches_its_truth_table)
    #[must_use]
    pub fn met(&self, other: &Area) -> Area {
        let mut blocks = Vec::new();
        for &mine in &self.blocks {
            for &theirs in &other.blocks {
                let both = mine.met(theirs);
                if !both.is_empty() {
                    blocks.push(both);
                }
            }
        }
        Area { blocks }
    }

    /// `other` に無い画素。
    ///
    /// # 契約
    /// - 後: 画素ごとに、自分にあって `other` に無いもの @test(sake_gdiplus_rules::clip::tests::every_combine_matches_its_truth_table)
    #[must_use]
    pub fn without(&self, other: &Area) -> Area {
        let mut blocks = self.blocks.clone();
        for &cut in &other.blocks {
            let mut left = Vec::new();
            for block in blocks {
                block.outside(cut, &mut left);
            }
            blocks = left;
        }
        Area { blocks }
    }

    /// どちらかにある画素。
    fn joined(&self, other: &Area) -> Area {
        let mut blocks = self.blocks.clone();
        blocks.extend(other.without(self).blocks);
        Area { blocks }
    }

    /// `how` の組み合わせ方で `new` を合わせた領域。
    ///
    /// # 契約
    /// - 後: 画素ごとの真偽値の表の通り @test(sake_gdiplus_rules::clip::tests::every_combine_matches_its_truth_table)
    #[must_use]
    pub fn combined(&self, new: &Area, how: Combine) -> Area {
        match how {
            Combine::Replace => new.clone(),
            Combine::Intersect => self.met(new),
            Combine::Union => self.joined(new),
            Combine::Xor => self.without(new).joined(&new.without(self)),
            Combine::Exclude => self.without(new),
            Combine::Complement => new.without(self),
        }
    }

    /// 全ての画素を (列, 行) だけずらす。限りの無い領域は変わらない。
    ///
    /// # 契約
    /// - 後: ずらした先が限りの無い正方形の外なら切る @test(sake_gdiplus_rules::clip::tests::a_move_keeps_the_count)
    #[must_use]
    pub fn moved(&self, across: Real, down: Real) -> Area {
        if self.is_everything() {
            return self.clone();
        }
        let (across, down) = (edge(across), edge(down));
        let blocks = self
            .blocks
            .iter()
            .map(|block| Block {
                left: block.left.saturating_add(across),
                top: block.top.saturating_add(down),
                right: block.right.saturating_add(across),
                bottom: block.bottom.saturating_add(down),
            })
            .map(|block| block.met(Block::EVERYTHING))
            .filter(|block| !block.is_empty())
            .collect();
        Area { blocks }
    }
}
