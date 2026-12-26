//! 装置の再帰する錠 (ID3D10Multithread::Enter・Leave)。
//!
//! 持ち主は何度でも入れて、同じ回数出ると空く。空くときに待つ者がいれば、待った順の先頭へそのまま渡す (guest/d3d10mt.golden)。

use sake_save::Save;

/// 持ち主と、重ねて入った回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Held<T> {
    /// 持ち主。
    #[save(1)]
    by: T,
    /// 重ねて入った回数 (1 以上)。
    #[save(2)]
    depth: u32,
}

/// 再帰する錠と、待つ者の順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Gate<T> {
    /// 持ち主。空いていれば `None`。
    #[save(1)]
    held: Option<Held<T>>,
    /// 待つ者。先頭が次の持ち主。
    #[save(2)]
    queue: Vec<T>,
}

impl<T> Default for Gate<T> {
    fn default() -> Self {
        Gate { held: None, queue: Vec::new() }
    }
}

/// 入ろうとした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entered {
    /// 持ち主になった (重ねて入った)。
    Taken,
    /// 待つ者に並んだ。
    Queued,
}

/// 出られない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 持ち主でない者が出ようとした。
    NotHeld,
    /// 重ねて入った回数が尽きた。
    TooDeep,
}

impl<T: Copy + PartialEq> Gate<T> {
    /// `who` が入る。
    ///
    /// # 契約
    /// - 拒む: 重ねた回数が 2^32 に届けば [`Refused::TooDeep`]
    /// - 後: 空いているか `who` が持ち主なら `Taken`、他の持ち主がいれば末尾に並んで `Queued` @test(tests::the_holder_nests_and_others_queue)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub fn enter(&mut self, who: T) -> Result<Entered, Refused> {
        match &mut self.held {
            None => {
                self.held = Some(Held { by: who, depth: 1 });
                Ok(Entered::Taken)
            }
            Some(held) if held.by == who => {
                held.depth = held.depth.checked_add(1).ok_or(Refused::TooDeep)?;
                Ok(Entered::Taken)
            }
            Some(_) => {
                self.queue.push(who);
                Ok(Entered::Queued)
            }
        }
    }

    /// `who` が一度出る。空いて待つ者に渡したなら、その者。
    ///
    /// # 契約
    /// - 拒む: `who` が持ち主でなければ [`Refused::NotHeld`]
    /// - 後: 回数が一つ減り、0 になれば先頭の待つ者が回数 1 の持ち主になる (いなければ空く) @test(tests::the_holder_nests_and_others_queue)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub fn leave(&mut self, who: T) -> Result<Option<T>, Refused> {
        let held = self.held.as_mut().filter(|held| held.by == who).ok_or(Refused::NotHeld)?;
        if let Some(depth) = held.depth.checked_sub(1).filter(|depth| *depth > 0) {
            held.depth = depth;
            return Ok(None);
        }
        let next = if self.queue.is_empty() { None } else { Some(self.queue.remove(0)) };
        self.held = next.map(|by| Held { by, depth: 1 });
        Ok(next)
    }

    /// 待っている `who` を順から除く (待ったまま終わったスレッド)。持ち主になった後は何もしない。
    ///
    /// # 契約
    /// - 後: `who` は待つ者にいない @test(tests::the_holder_nests_and_others_queue)
    /// - 変える: self
    pub fn forget(&mut self, who: T) {
        self.queue.retain(|waiting| *waiting != who);
    }
}

#[cfg(test)]
mod tests {
    use super::{Entered, Gate, Refused};
    use proptest::prelude::*;

    #[test]
    fn the_holder_nests_and_others_queue() {
        let mut gate = Gate::<u32>::default();
        assert_eq!(gate.leave(1), Err(Refused::NotHeld));
        assert_eq!(gate.enter(1), Ok(Entered::Taken));
        assert_eq!(gate.enter(1), Ok(Entered::Taken));
        assert_eq!(gate.enter(2), Ok(Entered::Queued));
        assert_eq!(gate.enter(3), Ok(Entered::Queued));
        assert_eq!(gate.leave(2), Err(Refused::NotHeld));
        gate.forget(2);
        assert_eq!(gate.enter(2), Ok(Entered::Queued));
        assert_eq!(gate.leave(1), Ok(None));
        assert_eq!(gate.leave(1), Ok(Some(3)));
        assert_eq!(gate.leave(3), Ok(Some(2)));
        assert_eq!(gate.leave(2), Ok(None));
        assert_eq!(gate, Gate::default());
    }

    proptest! {
        /// 四つの者が好きな順に入り出しても、待つ者は持ち主がいる間だけいて、持ち主は並ばず、入った者は順に持ち主になる。
        #[test]
        fn every_waiter_is_served_in_order(steps in proptest::collection::vec((0_u32..4, any::<bool>()), 0..64)) {
            let mut gate = Gate::<u32>::default();
            let mut owner: Option<(u32, u32)> = None;
            let mut waiting: Vec<u32> = Vec::new();
            for (who, enter) in steps {
                // 待っているスレッドは呼べない。
                if waiting.contains(&who) {
                    continue;
                }
                if enter {
                    let got = gate.enter(who);
                    match owner {
                        None => { owner = Some((who, 1)); prop_assert_eq!(got, Ok(Entered::Taken)); }
                        Some((by, depth)) if by == who => { owner = Some((by, depth.saturating_add(1))); prop_assert_eq!(got, Ok(Entered::Taken)); }
                        Some(_) => { waiting.push(who); prop_assert_eq!(got, Ok(Entered::Queued)); }
                    }
                } else {
                    let got = gate.leave(who);
                    match owner {
                        Some((by, depth)) if by == who => {
                            if depth > 1 {
                                owner = Some((by, depth.saturating_sub(1)));
                                prop_assert_eq!(got, Ok(None));
                            } else {
                                let next = if waiting.is_empty() { None } else { Some(waiting.remove(0)) };
                                owner = next.map(|next| (next, 1));
                                prop_assert_eq!(got, Ok(next));
                            }
                        }
                        _ => prop_assert_eq!(got, Err(Refused::NotHeld)),
                    }
                }
            }
        }
    }

    proptest! {
        #[test]
        fn a_forgotten_waiter_is_never_served(waiters in proptest::collection::vec(1_u32..4, 0..16), gone in 1_u32..4) {
            let mut gate = Gate::<u32>::default();
            prop_assert_eq!(gate.enter(0), Ok(Entered::Taken));
            for who in waiters {
                prop_assert_eq!(gate.enter(who), Ok(Entered::Queued));
            }
            gate.forget(gone);
            let mut owner = 0;
            while let Ok(Some(next)) = gate.leave(owner) {
                prop_assert!(next != gone);
                owner = next;
            }
        }
    }
}
