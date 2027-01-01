//! 流れの再生位置と装置の位置 (IAudioClock と IAudioClock2、Windows 実機 guest/wasapiservice.golden)。
//!
//! 再生位置は、鳴らし始めてからの時間の分だけ途切れずに進み、返されたフレームの数で止まる。止めると装置が取った所まで進む。装置の位置は、鳴って
//! いる間に過ぎた周期の数で、空になっても進み、Reset でも戻らない。

use kome::Instant;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 一秒の、ナノ秒の数。
const NANOS: u64 = 1_000_000_000;

/// 周波数 `rate` で `nanos` ナノ秒の間のフレームの数。
fn frames_in(nanos: u64, rate: u32) -> u64 {
    let rate = u64::from(rate);
    // 秒と端数に分けて、掛け算が溢れないようにする。
    let seconds = nanos.wrapping_div(NANOS).saturating_mul(rate);
    seconds.saturating_add(nanos.wrapping_rem(NANOS).saturating_mul(rate).wrapping_div(NANOS))
}

/// 返されたフレームの数に対する再生の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Position {
    /// フレームの周波数。
    pub(super) rate: u32,
    /// Reset の後に返されたフレームの数。
    pub(super) written: u64,
    /// `since` の時の位置 (止まっていれば今の位置)。
    pub(super) base: u64,
    /// 鳴っていれば、`base` から進み始めた時刻。
    pub(super) since: Option<Instant>,
}

impl Position {
    /// 周波数 `rate` の、何も返されていない止まった位置。
    ///
    /// # 契約
    /// - 後: 位置は 0 @test(a_position_moves_with_time_and_stops_at_the_end)
    #[must_use]
    pub const fn new(rate: u32) -> Position {
        Position { rate, written: 0, base: 0, since: None }
    }

    /// 時刻 `now` の位置 (フレーム)。
    ///
    /// # 契約
    /// - 後: 返されたフレームの数を越えない @test(a_position_moves_with_time_and_stops_at_the_end)
    #[must_use]
    pub fn at(&self, now: Instant) -> u64 {
        let passed = self.since.map(|since| frames_in(now.nanos().saturating_sub(since.nanos()), self.rate)).absent(Absent::Unset, 0);
        self.base.saturating_add(passed).min(self.written)
    }

    /// 時刻 `now` に鳴らし始める。
    ///
    /// # 契約
    /// - 後: その時の位置から進む @test(a_position_moves_with_time_and_stops_at_the_end)
    pub const fn start(&mut self, now: Instant) {
        self.since = Some(now);
    }

    /// 時刻 `now` に止める。装置は `taken` フレームまで取っている。
    ///
    /// # 契約
    /// - 後: 位置は `taken` とその時の位置の大きい方で、進まない @test(a_position_moves_with_time_and_stops_at_the_end)
    pub fn stop(&mut self, now: Instant, taken: u64) {
        self.base = self.at(now).max(taken.min(self.written));
        self.since = None;
    }

    /// 時刻 `now` に `frames` フレームが返された。
    ///
    /// # 契約
    /// - 後: 返された数が増える。溜まりが尽きていた間の時間は位置に入らない @test(a_position_moves_with_time_and_stops_at_the_end)
    pub fn wrote(&mut self, now: Instant, frames: u32) {
        if self.since.is_some() && self.at(now) == self.written {
            self.base = self.written;
            self.since = Some(now);
        }
        self.written = self.written.saturating_add(u64::from(frames));
    }

    /// 溜まりを捨てる (Reset)。
    ///
    /// # 契約
    /// - 後: 位置は 0 @test(a_position_moves_with_time_and_stops_at_the_end)
    pub const fn clear(&mut self) {
        self.written = 0;
        self.base = 0;
    }
}

#[cfg(test)]
mod tests;
