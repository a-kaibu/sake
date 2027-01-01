//! まだ翻訳していない番地の熱さ。

use sake_ordered::{BTreeMap, BTreeSet};
use sake_isa::Address;

/// まだ翻訳していない入口の、参照実行器で入った回数。
pub(crate) struct Cold<A> {
    /// 入口ごとの回数。上限を超えるときは空にする (置き場と同じく、残す入口を選ばない)。
    pub(super) counts: BTreeMap<A, u32>,
    /// 回数がまとめて翻訳する回数に届いた入口 (次に翻訳する入口と一緒に翻訳する)。`counts` の部分集合。
    pub(super) warm: BTreeSet<A>,
}

/// 冷たい入口を翻訳するまでの回数と、数える入口の上限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Heat {
    /// 参照実行器でこの回数入った入口を、次に入ったときに翻訳する。
    pub(crate) translate_after: u32,
    /// 参照実行器でこの回数入った入口は、他の入口を翻訳するときに一緒に翻訳する。
    pub(crate) batch_after: u32,
    /// 数える入口の上限。
    pub(crate) most: usize,
}

impl<A: Address> Cold<A> {
    /// # 契約
    /// - 後: どの入口も数えていない @test(warm_entries_are_loaded_in_one_module)
    pub(crate) const fn new() -> Cold<A> {
        Cold { counts: BTreeMap::new(), warm: BTreeSet::new() }
    }

    /// まだ冷たい入口なら数えて `true`。回数が届いたら数えるのをやめて `false` (翻訳する)。
    ///
    /// # 契約
    /// - 後: 入口 `at` に参照実行器で入った回数が translate_after に届いていなければ数えて `true` (数えた回数が batch_after に届いたら warm に入れる)、届いたら数えるのをやめて `false`。数える入口が上限に届いたら全て忘れる @test(warm_entries_are_loaded_in_one_module)
    pub(crate) fn entered(&mut self, at: A, heat: Heat) -> bool {
        // 数えている入口は、表を一度だけ探して数える (解釈するブロックのたびに通る)。
        let runs = if let Some(count) = self.counts.get_mut(&at) {
            if *count >= heat.translate_after {
                self.forget(at);
                return false;
            }
            *count = count.saturating_add(1);
            *count
        } else {
            if heat.translate_after == 0 {
                return false;
            }
            if self.counts.len() >= heat.most {
                self.clear();
            }
            self.counts.insert(at, 1);
            1
        };
        if runs >= heat.batch_after {
            self.warm.insert(at);
        }
        true
    }

    /// 番地の最も小さい warm の入口を、warm から外して返す (数えは残す)。
    ///
    /// # 契約
    /// - 拒む: warm の入口が無ければ `None`
    /// - 後: 番地の最も小さい warm の入口。warm から外す @test(warm_entries_are_loaded_in_one_module)
    pub(crate) fn pop_warm(&mut self) -> Option<A> {
        self.warm.pop_first()
    }

    /// 入口 `at` を数えるのをやめる。
    ///
    /// # 契約
    /// - 後: 入口 `at` は数えていない @test(warm_entries_are_loaded_in_one_module)
    pub(crate) fn forget(&mut self, at: A) {
        self.counts.remove(&at);
        self.warm.remove(&at);
    }

    /// 全ての入口を数えるのをやめる。
    ///
    /// # 契約
    /// - 後: どの入口も数えていない @test(another_memory_with_the_same_generations_is_translated_again)
    pub(crate) fn clear(&mut self) {
        self.counts.clear();
        self.warm.clear();
    }
}
