//! 記憶域の番号を放す `FlsFree` と、後始末の関数を順に呼ぶ頼み。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::Index as Raw;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Cleanup;
use super::calls::{FiberSlots, slot};
use crate::word::{FALSE, TRUE};

/// 後始末の関数を一つ、その値で呼ぶ頼み。関数は値を返さないので、戻りには何も無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clean(pub Cleanup);

impl Ask for Clean {
    type Reply = ();
}

/// まだ呼んでいない後始末。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pending(Vec<Cleanup>);

impl Pending {
    /// 呼ぶ順に並んだ後始末 `cleanups`。
    #[must_use]
    pub const fn new(cleanups: Vec<Cleanup>) -> Self {
        Self(cleanups)
    }

    /// 次に呼ぶ後始末と、その後の残り。無ければ `None`。
    ///
    /// # 契約
    /// - 後: 先頭から一つずつ、全てを一度だけ @test(freeing_calls_every_cleanup_once_in_order)
    #[must_use]
    pub fn next(mut self) -> Option<(Clean, Self)> {
        if self.0.is_empty() {
            return None;
        }
        let first = self.0.remove(0);
        Some((Clean(first), self))
    }
}

/// `FlsFree(dwFlsIndex)`: 番号を放し、全てのスレッドとファイバーの値を消して、0 でない値ごとに後始末の関数を呼ぶ。
///
/// # 契約
/// - 拒む: 番号 0 は扱わない
/// - 後: 使っていない番号と範囲の外は INVALID_PARAMETER で FALSE。使っていれば、値を欄を作った順に呼んだスレッドの上で後始末してから TRUE。最後のエラーは成功なら変えない @test(freeing_calls_every_cleanup_once_in_order) @test(sake::guests fls::the_default_host_matches_windows)
pub struct FlsFree;

/// 残り `pending` の次を頼むか、終わる。
fn onward(pending: Pending) -> Step<Clean, Pending> {
    match pending.next() {
        Some((clean, rest)) => Step::Ask(clean, rest),
        None => Step::Done(Answer::new(TRUE)),
    }
}

impl Operation for FlsFree {
    type Args = (Raw,);
    type State<'a> = &'a mut dyn FiberSlots;
    type Ask = Clean;
    type Next = Pending;

    fn start(state: &mut dyn FiberSlots, (raw,): (Raw,)) -> Result<Step<Clean, Pending>, Halt> {
        let Some(index) = slot(raw.0)? else { return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, FALSE))) };
        match state.fls().free(index) {
            Some(cleanups) => Ok(onward(Pending::new(cleanups))),
            None => Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, FALSE))),
        }
    }

    fn resume(_: &mut dyn FiberSlots, pending: Pending, (): ()) -> Result<Step<Clean, Pending>, Halt> {
        Ok(onward(pending))
    }
}
