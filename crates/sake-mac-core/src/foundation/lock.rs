//! `NSLock` と `NSConditionLock` の状態。スレッドは一つなので、取れないロックを待つと終わらない: そういう呼び方は受け付けない。

/// 一つのロック。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lock {
    held: bool,
    condition: i64,
}

/// ロックへのメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// `lock`
    Lock,
    /// `tryLock`
    TryLock,
    /// `unlock`
    Unlock,
    /// `lockWhenCondition:`
    LockWhen(i64),
    /// `tryLockWhenCondition:`
    TryLockWhen(i64),
    /// `unlockWithCondition:`
    UnlockWith(i64),
    /// `condition`
    Condition,
}

impl Lock {
    /// `initWithCondition:` で作るロック。
    #[must_use]
    pub const fn with(condition: i64) -> Self {
        Self { held: false, condition }
    }

    /// `request` を行って答える (`tryLock` 系は取れたか、`condition` は条件)。値を返さないものは 0。
    ///
    /// # 契約
    /// - 拒む: 取れないロックを待つ呼び方と、持っていないロックの `unlock` は `None` で、状態は変えない
    /// - 後: 取れたら持っている @test(sake-mac-core foundation::lock::tests::requests_match_the_model)
    pub fn answer(&mut self, request: Request) -> Option<i64> {
        let free = !self.held;
        match request {
            Request::Condition => Some(self.condition),
            Request::Lock => free.then(|| {
                self.held = true;
                0
            }),
            Request::LockWhen(condition) => (free && self.condition == condition).then(|| {
                self.held = true;
                0
            }),
            Request::TryLock => {
                self.held = true;
                Some(i64::from(free))
            }
            Request::TryLockWhen(condition) => {
                let taken = free && self.condition == condition;
                self.held = self.held || taken;
                Some(i64::from(taken))
            }
            Request::Unlock => self.held.then(|| {
                self.held = false;
                0
            }),
            Request::UnlockWith(condition) => self.held.then(|| {
                *self = Self::with(condition);
                0
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Lock, Request};

    fn request() -> impl Strategy<Value = Request> {
        prop_oneof![
            Just(Request::Lock),
            Just(Request::TryLock),
            Just(Request::Unlock),
            (0_i64..3).prop_map(Request::LockWhen),
            (0_i64..3).prop_map(Request::TryLockWhen),
            (0_i64..3).prop_map(Request::UnlockWith),
            Just(Request::Condition),
        ]
    }

    proptest! {
        /// (モデル: 持ち主と条件の組を、断る条件を先に書いて更新する)
        #[test]
        fn requests_match_the_model(start in 0_i64..3, requests in proptest::collection::vec(request(), 0..30)) {
            let mut lock = Lock::with(start);
            let (mut held, mut condition) = (false, start);
            for request in requests {
                let expected = match request {
                    Request::Condition => Some(condition),
                    Request::Lock if held => None,
                    Request::LockWhen(wanted) if held || wanted != condition => None,
                    Request::Unlock | Request::UnlockWith(_) if !held => None,
                    Request::TryLock => Some(i64::from(!std::mem::replace(&mut held, true))),
                    Request::TryLockWhen(wanted) => {
                        let taken = !held && wanted == condition;
                        held |= taken;
                        Some(i64::from(taken))
                    }
                    Request::Lock | Request::LockWhen(_) => {
                        held = true;
                        Some(0)
                    }
                    Request::Unlock => {
                        held = false;
                        Some(0)
                    }
                    Request::UnlockWith(next) => {
                        held = false;
                        condition = next;
                        Some(0)
                    }
                };
                prop_assert_eq!(lock.answer(request), expected);
            }
        }
    }
}
