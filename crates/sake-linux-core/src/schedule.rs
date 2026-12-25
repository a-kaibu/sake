//! プロセスの順番と待ちの判断。プロセスの表は呼ぶ側が持ち、ここは値を受けて答えるだけ。

use crate::errno::Errno;
use crate::signal::{DefaultAction, Signal};
use crate::signals::{Cause, Queue, Sent, Signals};

/// `after` の次から一周する順番。`numbers` は小さい順のプロセスの番号で、`after` は最後になる。
///
/// # 契約
/// - 後: `numbers` の並べ替え。`after` より大きいものが先で、どちらも小さい順 @test(sake-linux-core schedule::tests::the_turn_goes_around)
#[must_use]
pub fn turns(numbers: impl Iterator<Item = u32> + Clone, after: u32) -> Vec<u32> {
    let mut order = Vec::new();
    for number in numbers.clone() {
        if number > after {
            order.push(number);
        }
    }
    for number in numbers {
        if number <= after {
            order.push(number);
        }
    }
    order
}

/// `wait4` の今の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reap {
    /// 終わったこの子を受け取る。
    Take(u32),
    /// 指す子が無い (ECHILD)。
    NoChild,
    /// 終わった子はまだ無く、待たない頼み (0 を答える)。
    Nothing,
    /// 子が終わるのを待つ。
    Wait,
}

/// 指す子 `children` (番号と、終わったか) から、`wait4` の答えを決める。`at_once` は待たない頼み (WNOHANG)。
///
/// # 契約
/// - 後: 終わった子のうち番号の一番小さいもの。子が無ければ `NoChild`、他は `at_once` なら `Nothing`、そうでなければ `Wait` @test(sake-linux-core schedule::tests::reaping_takes_the_lowest_ended_child)
#[must_use]
pub fn reap(children: impl Iterator<Item = (u32, bool)>, at_once: bool) -> Reap {
    let mut none = true;
    let mut lowest: Option<u32> = None;
    for (number, ended) in children {
        none = false;
        if ended && lowest.is_none_or(|lowest| number < lowest) {
            lowest = Some(number);
        }
    }
    match lowest {
        Some(number) => Reap::Take(number),
        None if none => Reap::NoChild,
        None if at_once => Reap::Nothing,
        None => Reap::Wait,
    }
}

/// どのプロセスも進めないときに、待つもの。`T` は時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle<T> {
    /// 入力が届くまで。時刻があれば、それより後は待たない。
    Input(Option<T>),
    /// この時刻まで。
    Until(T),
    /// 待っても何も進まない。
    Never,
}

/// 途中で待つ呼び出しの `waits` (起きる時刻と、入力を待つか) から、待つものを決める。
///
/// # 契約
/// - 後: 時刻は一番早いもの。入力を待つものが一つでもあれば `Input` @test(sake-linux-core schedule::tests::idling_waits_for_the_earliest)
#[must_use]
pub fn idle<T: Ord + Copy>(waits: impl Iterator<Item = (Option<T>, bool)>) -> Idle<T> {
    let mut earliest: Option<T> = None;
    let mut reads = false;
    for (until, input) in waits {
        reads |= input;
        earliest = match (earliest, until) {
            (Some(now), Some(other)) => Some(now.min(other)),
            (now, other) => now.or(other),
        };
    }
    match earliest {
        _ if reads => Idle::Input(earliest),
        Some(until) => Idle::Until(until),
        None => Idle::Never,
    }
}

/// シグナルを送れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 子を待って止まっている親を終わらせる。
    KillWaiter,
    /// 止めるシグナル。
    Stop(Signal),
}

/// 宛先の設定 `signals` に、シグナルを残して、送った側への答えを返す。`suspended` は、宛先が子を待って止まっているか。
///
/// # 契約
/// - 拒む: 止める既定の動作と、止まっている宛先を終わらせるシグナル。どちらも `signals` を変えない
/// - 後: 答えは 0。スレッドを指したシグナルが一杯なら EAGAIN @test(signals_are_sent_like_linux) @test(sake-linux-core schedule::tests::refused_signals_change_nothing)
/// - 変える: signals
pub fn post(signals: &mut Signals, suspended: bool, signal: Signal, cause: Cause, queue: Queue) -> Result<u64, Refused> {
    let by_default = signals.defaults(signal);
    if by_default && signal.default_action() == DefaultAction::Stops {
        return Err(Refused::Stop(signal));
    }
    if by_default && suspended && signal.default_action() == DefaultAction::Ends {
        return Err(Refused::KillWaiter);
    }
    Ok(match signals.post(signal, cause, queue) {
        Sent::Full if queue == Queue::Thread => u64::from(Errno::Again.number()).wrapping_neg(),
        Sent::Full | Sent::Ends | Sent::Passed => 0,
    })
}

/// プロセスの終わり方のうち、親に伝わるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// 終了コードで終わった。
    Code(u8),
    /// シグナルで終わった。
    Signal(Signal),
}

impl Exit {
    /// `wait4` の書く、終わり方の語。
    ///
    /// # 契約
    /// - 後: 終了コードは上の 8 ビット、シグナルは番号 @test(processes_behave_like_linux) @test(sake-linux-core schedule::tests::exits_are_told_apart)
    #[must_use]
    pub fn word(self) -> u32 {
        match self {
            Exit::Code(code) => u32::from(code) << 8,
            Exit::Signal(signal) => u32::from(signal.number()),
        }
    }

    /// SIGCHLD の si_code (CLD_EXITED か CLD_KILLED) と si_status。
    ///
    /// # 契約
    /// - 後: 終了コードは (1, コード)、シグナルは (2, 番号) @test(handlers_run_like_linux) @test(sake-linux-core schedule::tests::exits_are_told_apart)
    #[must_use]
    pub fn child(self) -> (u32, u32) {
        match self {
            Exit::Code(code) => (1, u32::from(code)),
            Exit::Signal(signal) => (2, u32::from(signal.number())),
        }
    }
}

#[cfg(test)]
mod tests;
