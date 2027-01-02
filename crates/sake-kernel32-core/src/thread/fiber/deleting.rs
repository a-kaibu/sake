//! ファイバーを消す `DeleteFiber` の進み方。

#[cfg(test)]
mod tests;

use sake_mem::guest::Va;
use sake_save::Save;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Fibered;
use super::calls::{Deleting, delete_fiber, discard};
use crate::thread::fls::freeing::{Clean, Pending};

/// `DeleteFiber` の触る所。預かる続きの種類 ([`Fibered::Saved`]) を隠す。
pub trait Records {
    /// [`delete_fiber`]。
    ///
    /// # Errors
    ///
    /// [`delete_fiber`] と同じ。
    fn forsake(&mut self, record: Va) -> Result<Deleting, Halt>;

    /// [`discard`]。
    ///
    /// # Errors
    ///
    /// [`discard`] と同じ。
    fn release(&mut self, record: Va) -> Result<Answer, Halt>;
}

impl<S: Fibered> Records for S {
    fn forsake(&mut self, record: Va) -> Result<Deleting, Halt> {
        delete_fiber(self, record)
    }

    fn release(&mut self, record: Va) -> Result<Answer, Halt> {
        discard(self, record)
    }
}

/// `DeleteFiber` の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errand {
    /// 後始末の関数を呼ぶ。
    Clean(Clean),
    /// 呼んだスレッドを、この終了コードで終える。答えは届かない。
    EndThread(u32),
}

impl Ask for Errand {
    type Reply = ();
}

/// 頼みの後。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 残りの後始末を終えたら、この記録のファイバーを放す。
    Cleaning(Va, Pending),
    /// スレッドを終えた。
    Ended,
}

/// 今のファイバーを消したスレッドの終了コード。
const ENDED: u32 = 1;

/// `DeleteFiber(lpFiber)`。
///
/// # 契約
/// - 拒む: 知らない番地と、他のスレッドの上で動いているファイバーは扱わない
/// - 後: 今のファイバーならスレッドを終了コード 1 で終える。他は FLS の後始末を順に呼んでから、スタックと記録を放す @test(a_fiber_goes_only_after_its_cleanups) @test(sake::guests fiber::the_default_host_matches_windows)
pub struct DeleteFiber;

/// 残り `pending` の次を頼むか、ファイバー `record` を放して終わる。
fn onward(state: &mut dyn Records, record: Va, pending: Pending) -> Result<Step<Errand, Next>, Halt> {
    match pending.next() {
        Some((clean, rest)) => Ok(Step::Ask(Errand::Clean(clean), Next::Cleaning(record, rest))),
        None => Ok(Step::Done(state.release(record)?)),
    }
}

impl Operation for DeleteFiber {
    type Args = (Va,);
    type State<'a> = &'a mut dyn Records;
    type Ask = Errand;
    type Next = Next;

    fn start(state: &mut dyn Records, (record,): (Va,)) -> Result<Step<Errand, Next>, Halt> {
        match state.forsake(record)? {
            Deleting::EndsThread => Ok(Step::Ask(Errand::EndThread(ENDED), Next::Ended)),
            Deleting::Cleans(cleanups) => onward(state, record, Pending::new(cleanups)),
        }
    }

    fn resume(state: &mut dyn Records, next: Next, (): ()) -> Result<Step<Errand, Next>, Halt> {
        match next {
            Next::Cleaning(record, pending) => onward(state, record, pending),
            Next::Ended => Err(crate::exception::thread::broken("終えたスレッドへ答えが届いた")),
        }
    }
}
