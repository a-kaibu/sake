//! 届いたシグナルを、捨てる・既定の動きをする・ハンドラを呼ぶ、のどれにするか。

use super::{Action, Actions, DEFAULT, IGNORE, NO_DEFER, Number, ON_STACK, RESET_HANDLER, Alternate, blockable};
use crate::signal::{Sent, sent};

/// スレッドごとのシグナルの状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Threaded {
    /// 止めている集まり。
    pub mask: u32,
    /// 届いて、まだ扱っていない集まり。
    pub pending: u32,
    /// 別のスタック。
    pub stack: Alternate,
}

/// 届いた番号が捨てられる動作か。
fn discarded(actions: &Actions, number: Number) -> bool {
    match actions.action(number).handler {
        IGNORE => true,
        DEFAULT => sent(i32::from(number.get())) == Sent::Dropped,
        _ => false,
    }
}

impl Threaded {
    /// シグナルがこのスレッドに届いた。
    ///
    /// # 契約
    /// - 後: 捨てる動作 (`SIG_IGN` か、既定が何もしないもの) なら、止めていても待たせない。他は待つ集まりに加える
    ///   @test(an_ignored_signal_is_not_kept)
    pub fn post(&mut self, actions: &Actions, number: Number) {
        if !discarded(actions, number) {
            self.pending |= number.bit();
        }
    }

    /// 捨てる動作に置き換えた番号の、待っているものを捨てる。
    pub fn forget(&mut self, actions: &Actions, number: Number) {
        if discarded(actions, number) {
            self.pending &= !number.bit();
        }
    }
}

/// 次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// 扱うものが無い。
    Nothing,
    /// 既定の動き (プロセスの終わりか停止)。
    Default(Sent),
    /// ハンドラを呼ぶ。
    Handle(Handled),
}

/// 呼ぶハンドラと、呼ぶ前の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handled {
    /// 番号。
    pub number: Number,
    /// 呼ぶ動作 (`SA_RESETHAND` で消す前のもの)。
    pub action: Action,
    /// 呼ぶ前のマスク (ハンドラから戻ると、これになる)。
    pub before: u32,
}

impl Handled {
    /// 別のスタックへ移して呼ぶか。
    ///
    /// # 契約
    /// - 後: `SA_ONSTACK` で、別のスタックがあり、まだその上にいないとき @test(the_other_stack_is_taken_once)
    #[must_use]
    pub const fn switches(self, stack: Alternate) -> bool {
        self.action.flags & ON_STACK != 0 && !stack.disabled && !stack.on
    }
}

impl Threaded {
    /// 止めていない、待っているもののうち、番号の一番小さいものを扱う。
    ///
    /// # 契約
    /// - 後: ハンドラを呼ぶときは、マスクに動作のマスクと (`SA_NODEFER` でなければ) その番号を足し、`SA_RESETHAND` なら
    ///   動作を既定へ戻す (SIGILL と SIGTRAP は戻さない) @test(a_handler_runs_with_its_mask)
    /// - 後: 止めている番号は扱わない @test(a_handler_runs_with_its_mask)
    pub fn next(&mut self, actions: &mut Actions) -> Next {
        loop {
            let ready = self.pending & !self.mask;
            let lowest = ready.trailing_zeros().wrapping_add(1);
            let Some(number) = i32::try_from(lowest).ok().and_then(Number::new) else { return Next::Nothing };
            self.pending &= !number.bit();
            let action = actions.action(number);
            match action.handler {
                IGNORE => {}
                DEFAULT => match sent(i32::from(number.get())) {
                    Sent::Dropped | Sent::Invalid => {}
                    other @ (Sent::Ends(_) | Sent::Stops) => return Next::Default(other),
                },
                _ => {
                    let before = self.mask;
                    let own = if action.flags & NO_DEFER == 0 { number.bit() } else { 0 };
                    self.mask = blockable(before | action.mask | own);
                    if action.flags & RESET_HANDLER != 0 && !matches!(number.get(), 4 | 5) {
                        actions.put(number, Action::default());
                    }
                    return Next::Handle(Handled { number, action, before });
                }
            }
        }
    }
}
