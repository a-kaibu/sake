//! 装置の数 (`waveInGetNumDevs`・`waveOutGetNumDevs`) と、時計の分解能の要求 (`timeBeginPeriod`・`timeEndPeriod`)。

use core::num::NonZeroU32;

use sake_winapi::args::Millis;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::timer::{PERIOD_MAX, PERIOD_MIN, calls::{TIMERR_NOCANDO, TIMERR_NOERROR}};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// 時計の分解能の要求の、扱わない使い方。
    PeriodCase {
        ResolutionOverflow = "同じ分解能を 2^32 回要求する",
    }
}

/// 装置の数の関数の借りる状態。
pub struct Counting<'a> {
    /// 装置の数を尋ねたことがあるか。
    pub counted: &'a mut bool,
    /// 次の HWAVEOUT の番号 (0 なら装置を開いたことが無い)。
    pub next: u32,
    /// 仮想の音の装置があるか。
    pub speakers: bool,
}

/// 装置の数を尋ねる: 数えたことがあるか `counted`、次の HWAVEOUT の番号 `next`。
///
/// # 契約
/// - 後: 初めの問い合わせで、装置を開いたことが無ければ真。以後は偽 @kani(winmm_first_count) @test(prop_only_the_first_count_clears_the_error)
#[flux_rs::spec(fn(&mut bool, u32) -> bool)]
pub(crate) const fn first_count(counted: &mut bool, next: u32) -> bool {
    !core::mem::replace(counted, true) && next == 0
}

impl Counting<'_> {
    /// 装置の数 `devices` の答え。初めの問い合わせなら最後のエラーを 0 にする。
    ///
    /// # 契約
    /// - 後: 装置をまだ数えても開いてもいないプロセスなら最後のエラーは 0、他は変えない (guest/oncewavein.golden・guest/netmisc.golden の wavein) @test(prop_only_the_first_count_clears_the_error)
    const fn answer(self, devices: u32) -> Answer {
        if first_count(self.counted, self.next) { Answer::fail(WinError::SUCCESS, devices) } else { Answer::new(devices) }
    }
}

/// waveInGetNumDevs。
///
/// # 契約
/// - 後: sake の機械に録音の装置は無いので 0 @test(prop_only_the_first_count_clears_the_error) @test(sake::guests oncewavein::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn wave_in_get_num_devs(state: Counting<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(state.answer(0))
}

/// midiInGetNumDevs。
///
/// # 契約
/// - 後: sake の機械に録音の装置は無いので 0 で、最後のエラーは変えない @test(prop_there_is_no_midi_input) @test(sake::guests recording::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn midi_in_get_num_devs((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}

/// waveOutGetNumDevs。
///
/// # 契約
/// - 後: 仮想の音の装置があれば 1、無ければ 0 @test(prop_only_the_first_count_clears_the_error) @test(sake::guests oncewavein::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub const fn wave_out_get_num_devs(state: Counting<'_>, (): ()) -> Result<Answer, Halt> {
    let devices = if state.speakers { 1 } else { 0 };
    Ok(state.answer(devices))
}

/// 要求できる分解能 (1 から 1000000 ミリ秒) なら、その 0 でない数。
///
/// # 契約
/// - 後: 範囲の中なら `Some`、外なら `None` @test(prop_periods_in_range_are_asked) @test(sake::guests mmtimer::the_default_host_matches_windows)
fn requested_period(period: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(period).filter(|period| (PERIOD_MIN..=PERIOD_MAX).contains(&period.get()))
}

/// 分解能の要求を一つ数える頼み。数えられたかが返る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestPeriod(pub NonZeroU32);

impl Ask for RequestPeriod {
    type Reply = bool;
}

/// 分解能の要求を一つ取り消す頼み。要求があったかが返る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WithdrawPeriod(pub NonZeroU32);

impl Ask for WithdrawPeriod {
    type Reply = bool;
}

/// timeBeginPeriod。
///
/// # 契約
/// - 拒む: 同じ分解能を 2^32 回要求するとき
/// - 後: 1 から 1000000 なら [`RequestPeriod`] で要求を数えて TIMERR_NOERROR、範囲の外は TIMERR_NOCANDO @test(prop_periods_in_range_are_asked) @test(sake::guests mmtimer::the_default_host_matches_windows)
pub struct BeginPeriod;

impl Operation for BeginPeriod {
    type Args = (Millis,);
    type State<'a> = ();
    type Ask = RequestPeriod;
    type Next = ();

    fn start((): (), (period,): (Millis,)) -> Result<Step<RequestPeriod, ()>, Halt> {
        Ok(match requested_period(period.0) {
            Some(period) => Step::Ask(RequestPeriod(period), ()),
            None => Step::Done(Answer::new(TIMERR_NOCANDO)),
        })
    }

    fn resume((): (), (): (), counted: bool) -> Result<Step<RequestPeriod, ()>, Halt> {
        if counted { Ok(Step::Done(Answer::new(TIMERR_NOERROR))) } else { Err(Halt::Refused(PeriodCase::ResolutionOverflow.into())) }
    }
}

/// timeEndPeriod。
///
/// # 契約
/// - 後: 同じ分解能の要求が残っていれば [`WithdrawPeriod`] で一つ減らして TIMERR_NOERROR、無ければ TIMERR_NOCANDO @test(prop_periods_in_range_are_asked) @test(sake::guests mmtimer::the_default_host_matches_windows)
pub struct EndPeriod;

impl Operation for EndPeriod {
    type Args = (Millis,);
    type State<'a> = ();
    type Ask = WithdrawPeriod;
    type Next = ();

    fn start((): (), (period,): (Millis,)) -> Result<Step<WithdrawPeriod, ()>, Halt> {
        Ok(match requested_period(period.0) {
            Some(period) => Step::Ask(WithdrawPeriod(period), ()),
            None => Step::Done(Answer::new(TIMERR_NOCANDO)),
        })
    }

    fn resume((): (), (): (), withdrawn: bool) -> Result<Step<WithdrawPeriod, ()>, Halt> {
        Ok(Step::Done(Answer::new(if withdrawn { TIMERR_NOERROR } else { TIMERR_NOCANDO })))
    }
}
