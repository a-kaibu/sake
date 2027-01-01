//! `dispatch_semaphore_t` の数え方 (macOS 26 Intel、kikizake の組 dynamic)。
//!
//! 待つ呼び出しは起こされるまで同じ呼び出しをやり直すので、待っているスレッドを覚え、起こしたスレッドには次の呼び出しで
//! 取れたと答える。

/// 待つ時間が過ぎた (`KERN_OPERATION_TIMED_OUT`)。
pub const TIMED_OUT: u64 = 49;

/// `dispatch_time_t`。起動からのナノ秒の時刻か、[`NOW`] か [`FOREVER`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deadline(pub u64);

/// いま。
pub const NOW: Deadline = Deadline(0);
/// 限りなし。
pub const FOREVER: Deadline = Deadline(u64::MAX);

/// 待つ期限が `now` (起動からのナノ秒) までに過ぎたか。
///
/// # 契約
/// - 後: いまは過ぎていて、限りなしは過ぎない。ほかは期限の時刻から過ぎる @test(a_deadline_passes_when_the_clock_reaches_it)
#[must_use]
pub const fn expired(deadline: Deadline, now: u64) -> bool {
    deadline.0 == NOW.0 || (deadline.0 != FOREVER.0 && now >= deadline.0)
}

/// `dispatch_time(when, delta)`。`when` が [`NOW`] なら `now` から数える。
///
/// # 契約
/// - 後: 限りなしは限りなしのまま、ほかは `delta` だけ先 (過去へは 1 で止まり、あふれは限りなし) @test(a_later_time_is_counted_from_its_base)
#[must_use]
pub const fn later(when: Deadline, delta: i64, now: u64) -> Deadline {
    if when.0 == FOREVER.0 {
        return FOREVER;
    }
    let base = if when.0 == NOW.0 { now } else { when.0 };
    let after = base.saturating_add_signed(delta);
    Deadline(if after == NOW.0 { 1 } else { after })
}

/// `dispatch_semaphore_wait` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waited {
    /// 一つ取った。
    Taken,
    /// 時間が過ぎた。
    TimedOut,
    /// 起こされるか時間が過ぎるまで、同じ呼び出しを続ける。
    Blocked,
}

/// 一つの semaphore。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Semaphore {
    /// 作ったときの値。
    original: i64,
    /// 今の値。負は、その数のスレッドが待っている。
    value: i64,
    /// 待っているスレッド (待ち始めた順)。
    waiting: Vec<u64>,
    /// 起こされて、まだ答えを受け取っていないスレッド。
    woken: Vec<u64>,
}

impl Semaphore {
    /// `dispatch_semaphore_create(value)`。負の値は作れない。
    ///
    /// # 契約
    /// - 後: 負でない値だけ作る @test(a_negative_value_makes_nothing)
    #[must_use]
    pub const fn new(value: i64) -> Option<Semaphore> {
        if value < 0 { None } else { Some(Semaphore { original: value, value, waiting: Vec::new(), woken: Vec::new() }) }
    }

    /// `thread` が待つ。`expired` は期限が過ぎたか。
    ///
    /// # 契約
    /// - 後: 値があれば取り、無ければ起こされるまで待つ。期限が過ぎれば取らずに戻り、値は変わらない @test(the_value_counts_the_waits_and_signals)
    pub fn wait(&mut self, thread: u64, expired: bool) -> Waited {
        if let Some(at) = self.woken.iter().position(|woken| *woken == thread) {
            self.woken.remove(at);
            return Waited::Taken;
        }
        if let Some(at) = self.waiting.iter().position(|waiting| *waiting == thread) {
            if !expired {
                return Waited::Blocked;
            }
            self.waiting.remove(at);
            self.value = self.value.saturating_add(1);
            return Waited::TimedOut;
        }
        if self.value > 0 {
            self.value = self.value.saturating_sub(1);
            Waited::Taken
        } else if expired {
            Waited::TimedOut
        } else {
            self.value = self.value.saturating_sub(1);
            self.waiting.push(thread);
            Waited::Blocked
        }
    }

    /// `dispatch_semaphore_signal`。待っているスレッドを起こしたら `true`。
    ///
    /// # 契約
    /// - 後: 値を一つ足し、待つスレッドがあれば一番早く待ち始めたものを起こす @test(the_value_counts_the_waits_and_signals)
    pub fn signal(&mut self) -> bool {
        self.value = self.value.saturating_add(1);
        if self.waiting.is_empty() {
            return false;
        }
        let first = self.waiting.remove(0);
        self.woken.push(first);
        true
    }

    /// 解放できるか。値が作ったときより小さい (使っている) semaphore の解放は、macOS がプロセスを止める。
    ///
    /// # 契約
    /// - 後: 値が作ったとき以上なら解放できる @test(the_value_counts_the_waits_and_signals)
    #[must_use]
    pub const fn idle(&self) -> bool {
        self.value >= self.original
    }
}

#[cfg(test)]
mod tests;
