//! 一つの輪の、使えるのを待っている要求の並び。

use super::completion::{Completion, MORE};
use super::poll::{Poll, Woke};

/// 一つの輪の、使えるのを待っている要求。出した順に持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Polls(Vec<Poll>);

impl Polls {
    /// 要求を足す。
    pub fn arm(&mut self, poll: Poll) {
        self.0.push(poll);
    }

    /// 待っているものが無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 待っているもの。新しい順 (起こされる順)。
    pub fn newest_first(&self) -> impl Iterator<Item = &Poll> {
        self.0.iter().rev()
    }

    /// `wanted` に当てはまる最も新しいものを取り出す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 取り出したものは待たない @test(sake-linux-core uring::tests::polling::polls_are_taken_newest_first)
    pub fn take(&mut self, wanted: impl Fn(&Poll) -> bool) -> Option<Poll> {
        let at = self.0.iter().rposition(wanted)?;
        Some(self.0.remove(at))
    }

    /// 出したスレッドが `alive` でない要求に、終わった印を付ける。Linux と同じく、起こされるまでは残る。
    ///
    /// # 契約
    /// - 後: 印の無い要求のスレッドは全て `alive` @test(sake-linux-core uring::tests::polling::polls_are_taken_newest_first)
    pub fn orphan(&mut self, alive: impl Fn(u32) -> bool) {
        for poll in &mut self.0 {
            poll.orphaned |= !alive(poll.thread);
        }
    }

    /// 要求を入れ替える (移し終えた長さを覚える)。並びは変えない。
    pub fn advance(&mut self, at: &Poll, done: u32) {
        if let Some(poll) = self.0.iter_mut().find(|poll| *poll == at)
            && let Some(then) = &mut poll.then
        {
            then.done = done;
        }
    }

    /// `ready` に尋ね、起きた要求の答えを置く形にする。`ready` の `None` は調べる必要が無い (起こされていない)。終わったスレッドの要求は、
    /// 操作を残していても取り消した答えになる (古い順)。他は新しい順。何度も答える要求は、`room` に空きがある間は
    /// `F_MORE` の答えを置いて残り、無いか、輪が答えを置いて起こしたのなら、`F_MORE` の無い答えで終わる。
    ///
    /// # 契約
    /// - 拒む: `ready` の失敗
    /// - 後: 一度だけ答える要求は、起きたことが 0 でなければ待たない。答えはその旗か取り消し。起きただけの `quiet`
    ///   のものは置かない @test(sake-linux-core uring::tests::polling::polls_are_taken_newest_first)
    /// - 後: 何度も答える要求は `room` の分だけ残る @test(sake-linux-core uring::tests::polling::repeating_polls_stay_while_there_is_room)
    pub fn fire<E>(&mut self, room: u32, mut ready: impl FnMut(&Poll) -> Result<Option<Woke>, E>) -> Result<Vec<Fired>, E> {
        let (mut fired, mut room) = (Vec::new(), room);
        let mut at = 0;
        while let Some(poll) = self.0.get(at) {
            if poll.orphaned && ready(poll)?.is_some_and(|woke| woke.events != 0) {
                let poll = self.0.remove(at);
                room = room.saturating_sub(1);
                fired.push(Fired { poll, answer: Some(poll.canceled()), ended: true });
            } else {
                at = at.saturating_add(1);
            }
        }
        let mut at = self.0.len();
        while let Some(before) = at.checked_sub(1) {
            at = before;
            // (後で操作を行う要求は、行う側が取り出す)
            let Some(poll) = self.0.get_mut(at).filter(|poll| !poll.orphaned && poll.then.is_none()) else { continue };
            let Some(Woke { events, stirred }) = ready(poll)? else { continue };
            if events == 0 {
                continue;
            }
            let mut answer = Completion { user_data: poll.user_data, result: events.into(), flags: 0, chain: poll.chain, hidden: poll.quiet };
            let ended = match poll.repeating {
                Some(repeating) if room > 0 && !(repeating.of_ring && stirred) => {
                    (answer.flags, answer.chain) = (MORE, None);
                    false
                }
                Some(_) | None => true,
            };
            let placed = (!poll.quiet || poll.chain.is_some()).then_some(answer);
            room = room.saturating_sub(u32::from(placed.is_some()));
            let poll = if ended { self.0.remove(at) } else { *poll };
            fired.push(Fired { poll, answer: placed, ended });
        }
        Ok(fired)
    }
}

/// 起きた要求。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fired {
    /// 起きた要求。
    pub poll: Poll,
    /// 置く答え。
    pub answer: Option<Completion>,
    /// もう待たない。
    pub ended: bool,
}
