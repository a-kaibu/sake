//! 開いている通知の記述子の、知らせの列の全て。

use std::collections::BTreeMap;

use super::notify::Queue;

/// 番号ごとの知らせの列。番号は記述子が指すもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listeners {
    queues: BTreeMap<u64, Queue>,
    /// 次の記述子の番号。
    next: u64,
}

/// 知らせの番号の間を空ける幅。列ごとの番号が重ならない。
const STRIDE: u64 = 1 << 32;

impl Listeners {
    /// 新しい列を作り、記述子の番号を返す。
    ///
    /// # 契約
    /// - 後: 番号は重ならず、知らせの番号も列ごとに重ならない @test(sake-linux-core seccomp::notify::tests::listeners_are_numbered_apart)
    pub fn open(&mut self, killable: bool) -> u64 {
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.queues.insert(id, Queue::new(id.wrapping_mul(STRIDE).wrapping_add(1), killable));
        id
    }

    /// 番号の列。
    ///
    /// # 契約
    /// - 後: 閉じていなければ列 @test(sake-linux-core seccomp::notify::tests::listeners_are_numbered_apart)
    pub fn get_mut(&mut self, id: u64) -> Option<&mut Queue> {
        self.queues.get_mut(&id)
    }

    /// 記述子を閉じたので、列を忘れる。
    ///
    /// # 契約
    /// - 後: 番号の列は無い @test(sake-linux-core seccomp::notify::tests::listeners_are_numbered_apart)
    pub fn close(&mut self, id: u64) {
        self.queues.remove(&id);
    }

    /// 開いている列の番号。
    ///
    /// # 契約
    /// - 後: 閉じていない番号の全て @test(sake-linux-core seccomp::notify::tests::listeners_are_numbered_apart)
    pub fn numbers(&self) -> impl Iterator<Item = u64> + '_ {
        self.queues.keys().copied()
    }
}
