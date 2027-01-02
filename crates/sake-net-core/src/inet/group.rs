//! `SO_REUSEPORT` の組: 同じ番地と port を持つソケットが、接続と伝文を分け合う。

use sake_num::{Absent, OrAbsent as _};

use super::{Endpoint, Group, Ports};

impl Ports {
    /// ソケット `id` の port を分け合う組の頼みを変える。
    pub fn group(&mut self, id: u64, group: Group) {
        if let Some(held) = self.held.get_mut(&id) {
            held.claim.group = group;
        }
    }

    /// `id` へ届くものを、同じ組のうち `takes` のものの中から、送り元 `from` の port で選んだソケット。組でなければ `id`。
    /// どれを選ぶかは `Linux` も決めていない (送り元と送り先のハッシュ) ので、同じ送り元が同じ相手に届くことだけを守る。
    ///
    /// # 契約
    /// - 後: 答えは `id` か、`id` と同じ番地・port・運び方・組で `takes` のもの。待ち受けている `id` には待ち受けている者だけ
    ///   @test(sake-net-core inet::group::tests::a_group_spreads_over_its_members)
    #[must_use]
    pub fn spread(&self, id: u64, from: Endpoint, takes: impl Fn(u64) -> bool) -> u64 {
        let Some(mine) = self.held.get(&id) else { return id };
        let mut members = Vec::new();
        for (other, held) in &self.held {
            let same = held.claim.transport == mine.claim.transport && held.claim.wanted == mine.claim.wanted && held.listening == mine.listening;
            if same && mine.claim.group.shares(held.claim.group) && takes(*other) {
                members.push(*other);
            }
        }
        let picked = usize::from(from.port).checked_rem(members.len()).and_then(|at| members.get(at));
        *picked.absent(Absent::NotFound, &id)
    }
}

#[cfg(test)]
mod tests;
