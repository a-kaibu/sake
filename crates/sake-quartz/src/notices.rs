//! フィルタグラフの出来事の列 (IMediaEvent)。並びと取り出しは Windows 実機 (guest/graphevent.golden) で測った。

use sake_save::Save;

/// EC_COMPLETE。
pub(super) const EC_COMPLETE: u32 = 1;
/// EC_CLOCK_CHANGED。
pub(super) const EC_CLOCK_CHANGED: u32 = 0x0D;
/// EC_PAUSED。
pub(super) const EC_PAUSED: u32 = 0x0E;

/// 届いた順に取り出す出来事。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Notices {
    #[save(1)]
    queue: Vec<u32>,
}

impl Notices {
    /// 出来事 `code` を列の終わりに足す。
    pub(super) fn push(&mut self, code: u32) {
        self.queue.push(code);
    }

    /// 一番古い出来事を取り出す。
    pub(super) fn pop(&mut self) -> Option<u32> {
        if self.queue.is_empty() { None } else { Some(self.queue.remove(0)) }
    }

    /// 出来事が無いか。
    pub(super) const fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// EC_COMPLETE が列にあるか。
    pub(super) fn completes(&self) -> bool {
        self.queue.contains(&EC_COMPLETE)
    }

    /// EC_COMPLETE まで (含めて) 取り出して捨て、あったか。無ければ空にする。
    pub(super) fn drain_to_completion(&mut self) -> bool {
        core::iter::from_fn(|| self.pop()).any(|code| code == EC_COMPLETE)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{EC_COMPLETE, Notices};

    proptest! {
        /// 取り出す順は足した順で、終わりの待ちは初めの EC_COMPLETE までを捨てる。
        #[test]
        fn notices_are_a_queue(codes in prop::collection::vec(0_u32..4, 0..12), wait: bool) {
            let mut notices = Notices::default();
            for &code in &codes {
                notices.push(code);
            }
            let mut rest = codes.clone();
            if wait {
                let at = codes.iter().position(|&code| code == EC_COMPLETE);
                prop_assert_eq!(notices.completes(), at.is_some());
                prop_assert_eq!(notices.drain_to_completion(), at.is_some());
                rest = at.map_or_else(Vec::new, |at| codes.iter().skip(at.saturating_add(1)).copied().collect());
            }
            let taken: Vec<u32> = core::iter::from_fn(|| notices.pop()).collect();
            prop_assert_eq!(taken, rest);
        }
    }
}
