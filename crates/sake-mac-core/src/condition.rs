//! `pthread_cond_t` の待ち行列 (macOS 26 Intel、kikizake の mac/objc/condition.m)。
//!
//! 欄には印だけを置き、待っているスレッドは libSystem の側が覚える。

use sake_num::Clamped as _;

use crate::time::{Moment, Timespec};

/// `pthread_cond_init` の後の印。
const MADE: u64 = 0x434F_4E44;
/// `PTHREAD_COND_INITIALIZER` の印。
const INITIALIZER: u64 = 0x3CB0_B1BB;
/// 欄のうち使う長さ。
pub const BYTES: usize = 8;
/// 1 秒のナノ秒。
const SECOND: i64 = 1_000_000_000;

/// 作った欄に書くバイト。
#[must_use]
pub const fn written() -> [u8; BYTES] {
    MADE.to_le_bytes()
}

/// 欄が作った条件変数か、静的な初期値か。
///
/// # 契約
/// - 後: [`written`] と静的な初期値だけ受ける @test(only_made_conditions_are_known)
#[must_use]
pub const fn made(bytes: [u8; BYTES]) -> bool {
    matches!(u64::from_le_bytes(bytes), MADE | INITIALIZER)
}

/// 一つの条件変数の待ち行列。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    /// 待っているスレッド (待ち始めた順)。
    waiting: Vec<u64>,
    /// 起こされて、まだ気付いていないスレッド。
    woken: Vec<u64>,
}

impl Queue {
    /// `thread` が待ち始める。
    pub fn wait(&mut self, thread: u64) {
        self.waiting.push(thread);
    }

    /// `pthread_cond_signal`: 一番早く待ち始めたスレッドを起こす。
    ///
    /// # 契約
    /// - 後: 起こすのは一つで、待ち始めた順 @test(waiters_wake_in_order)
    pub fn signal(&mut self) {
        if !self.waiting.is_empty() {
            let first = self.waiting.remove(0);
            self.woken.push(first);
        }
    }

    /// `pthread_cond_broadcast`: 待つ全てを起こす。
    pub fn broadcast(&mut self) {
        self.woken.append(&mut self.waiting);
    }

    /// `thread` が起こされたかを受け取る。起こされていなくて `expired` なら、待つのをやめる。
    ///
    /// # 契約
    /// - 後: 起こされた知らせは一度だけ受け取る @test(waiters_wake_in_order)
    pub fn answer(&mut self, thread: u64, expired: bool) -> Option<Waited> {
        if let Some(at) = self.woken.iter().position(|woken| *woken == thread) {
            self.woken.remove(at);
            return Some(Waited::Woken);
        }
        if !expired {
            return None;
        }
        self.waiting.retain(|waiting| *waiting != thread);
        Some(Waited::Expired)
    }

    /// 誰も待っていないか (`pthread_cond_destroy` できる)。
    #[must_use]
    pub const fn idle(&self) -> bool {
        self.waiting.is_empty() && self.woken.is_empty()
    }
}

/// 待ちの終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waited {
    /// 起こされた。
    Woken,
    /// 期限が過ぎた。
    Expired,
}

/// `pthread_cond_timedwait` の期限 (壁時計の `timespec`) が `now` の何ナノ秒先か。過ぎていれば 0、`tv_nsec` が範囲の外なら `None`。
///
/// # 契約
/// - 後: 期限と今の差で、過ぎた分は 0 @test(a_deadline_is_counted_from_now)
#[must_use]
pub fn left(Timespec { seconds, nanoseconds }: Timespec, now: Moment) -> Option<u64> {
    if !(0..SECOND).contains(&nanoseconds) {
        return None;
    }
    let at = i128::from(seconds).saturating_mul(i128::from(SECOND)).saturating_add(i128::from(nanoseconds));
    let now = i128::from(now.seconds).saturating_mul(i128::from(SECOND)).saturating_add(i128::from(now.microseconds).saturating_mul(1000));
    Some(u64::clamped(at.saturating_sub(now)))
}

#[cfg(test)]
mod tests;
