//! 流れの時刻: 鳴らし始めと止め、周波数、再生の位置と装置の位置。

use kome::Instant;
use sake_num::{Absent, OrAbsent as _};

use super::pace::PERIOD_FRAMES;
use super::position::Position;
use super::{Stream, grid};

impl Stream {
    /// 流れのフレームの周波数。
    ///
    /// # 契約
    /// - 後: 作った時の周波数 @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub const fn rate(&self) -> u32 {
        self.position.rate
    }

    /// フレームの周波数を `rate` にする (返される前)。
    ///
    /// # 契約
    /// - 後: 位置は 0 で、`rate` で進む @test(a_converting_stream_is_primed_once)
    pub const fn retime(&mut self, rate: u32) {
        self.position = Position::new(rate);
    }

    /// 時刻 `now` に鳴らし始める。
    ///
    /// # 契約
    /// - 後: 止まっていれば鳴らし始めて真、鳴っていれば偽 @test(the_device_takes_a_period_at_each_grid_line)
    pub const fn start(&mut self, now: Instant) -> bool {
        if self.running.is_some() {
            return false;
        }
        self.running = Some(grid(now));
        self.position.start(now);
        true
    }

    /// 時刻 `now` に止める (溜まりは残る)。
    ///
    /// # 契約
    /// - 後: 鳴っていたなら真で、再生の位置は装置が取った所まで進む @test(the_device_takes_a_period_at_each_grid_line)
    pub fn stop(&mut self, now: Instant) -> bool {
        if self.running.take().is_none() {
            return false;
        }
        let written = self.position.written;
        self.position.stop(now, written.saturating_sub(u64::from(self.queued)));
        true
    }

    /// 時刻 `now` の再生の位置 (フレーム)。
    ///
    /// # 契約
    /// - 後: [`Position::at`] の答え @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub fn position(&self, now: Instant) -> u64 {
        self.position.at(now)
    }

    /// 時刻 `now` の装置の位置 (フレーム): 鳴っていた間に過ぎた周期の分。
    ///
    /// # 契約
    /// - 後: 周期のフレームの数の倍数で、戻らない @test(the_device_takes_a_period_at_each_grid_line)
    #[must_use]
    pub fn device_position(&self, now: Instant) -> u64 {
        let ahead = self.running.map(|from| grid(now).saturating_sub(from)).absent(Absent::Unset, 0);
        self.periods.saturating_add(ahead).saturating_mul(u64::from(PERIOD_FRAMES))
    }
}
