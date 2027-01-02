//! 読み出しを除いた後の作用の番号の付け直し: 除く作用を飛ばして、残す作用に前から番号を付ける。

use alloc::vec::Vec;

use crate::ir::EffectId;

/// 読み出しを除いた後の作用の新しい番号。新しい番号はここだけが作る。
pub(crate) struct Renumber {
    /// 元の作用ごとに、その直前までに残す作用の数と、この作用を残すか。
    slots: Vec<Rank>,
    /// 残す作用の数。
    pub(crate) kept: usize,
}

struct Rank {
    before: EffectId,
    kept: bool,
}

impl Renumber {
    /// 除く作用 (`same` が `Some`) を飛ばして、残す作用に前から番号を付け直す。番号が 32 ビットに収まらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 新しい番号が 32 ビットに収まらなければ `None`
    /// - 後: 元の作用ごとに、残すなら前から数えた新しい番号、除くなら `None` @test(deduplicated_loads_match_the_reference)
    pub(crate) fn keeping<T>(same: &[Option<T>]) -> Option<Renumber> {
        let mut slots = Vec::with_capacity(same.len());
        let mut kept = 0usize;
        for removed in same {
            let keep = removed.is_none();
            slots.push(Rank { before: EffectId::at(kept)?, kept: keep });
            if keep {
                kept = kept.checked_add(1)?;
            }
        }
        Some(Renumber { slots, kept })
    }

    /// 元の作用 `old` の新しい番号。除いた作用か列の外なら `None` (呼ぶ側はブロックを変えない)。
    ///
    /// # 契約
    /// - 拒む: 除いた作用か列の外なら `None`
    /// - 後: 元の作用 `old` の新しい番号 @test(deduplicated_loads_match_the_reference)
    pub(crate) fn renumbered(&self, old: EffectId) -> Option<EffectId> {
        let rank = self.slots.get(old.index())?;
        rank.kept.then_some(rank.before)
    }

    /// 元の位置 `end` より前に残す作用の数 (命令の作用の範囲の付け直し)。列の長さを越える位置や 32 ビットに収まらない数は `None`。
    ///
    /// # 契約
    /// - 拒む: 列の長さを越える位置なら `None`
    /// - 後: 元の位置 `end` より前に残す作用の数 @test(deduplicated_loads_match_the_reference) @test(every_small_removal_mask_has_the_same_ranks_as_a_prefix_scan)
    pub(crate) fn kept_before(&self, end: u32) -> Option<u32> {
        let at = EffectId(end).index();
        if at == self.slots.len() {
            u32::try_from(self.kept).ok()
        } else {
            self.slots.get(at).map(|rank| rank.before.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 小さい除去の全組合せを、従来の先頭から数える方法と照合する。
    #[test]
    fn every_small_removal_mask_has_the_same_ranks_as_a_prefix_scan() {
        for len in 0..=8u32 {
            for mask in 0u16..1u16.checked_shl(len).unwrap() {
                let same: Vec<_> = (0..len).map(|at| ((mask.checked_shr(at).unwrap()) & 1 != 0).then_some(0)).collect();
                let ranks = Renumber::keeping(&same).unwrap();
                let mut kept = 0;
                for (at, removed) in same.iter().enumerate() {
                    let old = EffectId::at(at).unwrap();
                    assert_eq!(ranks.kept_before(old.0), Some(kept));
                    assert_eq!(ranks.renumbered(old), removed.is_none().then_some(EffectId(kept)));
                    kept = kept.checked_add(u32::from(removed.is_none())).unwrap();
                }
                assert_eq!(ranks.kept_before(len), Some(kept));
                assert_eq!(ranks.kept, usize::try_from(kept).unwrap());
                assert_eq!(ranks.kept_before(u32::MAX), None);
                assert_eq!(ranks.renumbered(EffectId(u32::MAX)), None);
            }
        }
    }
}
