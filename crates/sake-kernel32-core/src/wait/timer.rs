//! 待機可能タイマの、引数から決まる値。

use std::num::NonZeroU64;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 100 ナノ秒 (FILETIME と期限の単位) のナノ秒。
const UNIT_NANOS: u64 = 100;

/// 1 ミリ秒 (周期の単位) のナノ秒。
const NANOS_PER_MILLI: u64 = 1_000_000;

/// 期限 `due` (100 ナノ秒単位。負なら今からの相対、0 以上なら 1601 年からの UTC の絶対) までのナノ秒。`wall` は
/// 1601 年からの 100 ナノ秒の今の壁時計で、過ぎた絶対の期限は 0。
///
/// # 契約
/// - 後: 負なら `-due` × 100、0 以上なら `due - wall` (負なら 0) × 100 (溢れれば u64 の最大) @test(due_times_are_the_remaining_units) @kani(waitable_due_nanos) @test(sake::guests waittimer::the_default_host_matches_windows)
///
/// 篩型で絞らない: 期限と壁時計はどの値でも (引いて掛けて飽和するだけ)
#[must_use]
pub const fn due_nanos(wall: u64, due: i64) -> u64 {
    let units = if due < 0 { due.unsigned_abs() } else { due.cast_unsigned().saturating_sub(wall) };
    units.saturating_mul(UNIT_NANOS)
}

/// 周期が負だった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Negative;

/// SetWaitableTimer の周期 `millis` (符号つき 32 ビットのミリ秒) のナノ秒。0 なら一度だけ。
///
/// # 契約
/// - 拒む: 負なら `Err` (Windows 実機: guest/waitcycle.golden の negative)
/// - 後: 0 なら `None`、正ならそのミリ秒のナノ秒 @test(periods_are_milliseconds) @kani(waitable_periods)
///
/// 篩型で絞らない: 周期はどの値でも (符号を確かめて掛けるだけ)
pub fn cycle_period(millis: i32) -> Result<Option<NonZeroU64>, Negative> {
    let millis = u64::try_from(millis).map_err(|_| Negative)?;
    Ok(NonZeroU64::new(millis.saturating_mul(NANOS_PER_MILLI)))
}

/// CreateWaitableTimerEx の旗の言う、タイマの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimerFlags {
    /// CREATE_WAITABLE_TIMER_MANUAL_RESET: 待ちで合図が減らない。
    pub manual: bool,
    /// CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: 期限そのものに通知する。
    pub fine: bool,
}

impl TimerFlags {
    /// 旗の語 `word` の種類。
    ///
    /// # 契約
    /// - 拒む: 1 と 2 の外のビットがあれば `None`
    /// - 後: 1 があれば手動、2 があれば高分解能 @test(timer_flags_are_two_bits) @kani(waitable_flags) @test(sake::guests syncex::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
    #[must_use]
    pub const fn of(word: u32) -> Option<TimerFlags> {
        if word & !3 != 0 { None } else { Some(TimerFlags { manual: word & 1 != 0, fine: word & 2 != 0 }) }
    }
}

/// 理由 (REASON_CONTEXT) の一つの文字列か、文字列の並びの示し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reasoned {
    /// 文字列を一つ指す (POWER_REQUEST_CONTEXT_SIMPLE_STRING)。
    Simple,
    /// モジュールの文字列の番号と、埋め込む文字列の並び (POWER_REQUEST_CONTEXT_DETAILED_STRING)。
    Detailed,
    /// 理由を言わない (DIAGNOSTIC_REASON_NOT_SPECIFIED)。
    Unspecified,
}

/// REASON_CONTEXT の先頭の二つの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// 版。
    pub version: u32,
    /// 旗。
    pub flags: u32,
}

impl Reasoned {
    /// 先頭の欄の示し方。
    ///
    /// # 契約
    /// - 拒む: 版が 0 でないか、旗が 1・2・0x80000000 のどれでもなければ `None`
    /// - 後: 順に `Simple`・`Detailed`・`Unspecified` @test(only_three_reason_shapes_exist) @test(sake::guests timerapc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 版と旗はゲストの値で、u32 の全ての値をとる
    #[must_use]
    pub const fn of(Head { version, flags }: Head) -> Option<Reasoned> {
        match (version, flags) {
            (0, 1) => Some(Reasoned::Simple),
            (0, 2) => Some(Reasoned::Detailed),
            (0, 0x8000_0000) => Some(Reasoned::Unspecified),
            _ => None,
        }
    }
}
