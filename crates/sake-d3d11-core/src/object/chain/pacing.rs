//! 垂直の帰線を待つ Present の時刻。
//!
//! 出した画面は順に並び、間隔 n の画面は前の画面の n 回後の帰線から見える (間隔 0 は前の画面と同じ帰線)。Present は、
//! 決まった枚数だけ前の画面が見える時刻まで戻らない。実機の 60 Hz (Microsoft Basic Render Driver と実機の描画器):
//! 順に入れ替える出し方は装置の MaximumFrameLatency (既定 3) 枚前まで、写す出し方は表示中の窓で 1 枚前、隠れた窓で
//! その画面自体を待ち、間隔 0 は写す出し方では待たない。写す出し方の間隔 2 以上は実機では一回ごとの長さが揃わず、
//! ここでは間隔のとおりに並べる。

use core::num::NonZeroU64;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 覚える画面の数。待つ数の上限 (MaximumFrameLatency の 16) と、その画面自体。
const REMEMBERED: usize = 17;

/// 出した画面が見える時刻 (起点からのナノ秒、新しい順)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Queue([u64; REMEMBERED]);

/// 出す画面一枚。
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// 待つ垂直の帰線の数。
    pub interval: u32,
    /// 今の時刻 (起点からのナノ秒)。
    pub now: u64,
    /// 帰線の周期 (ナノ秒)。帰線は起点から周期ごと。
    pub period: NonZeroU64,
}

impl Queue {
    /// `frame` を並べる。
    ///
    /// # 契約
    /// - 後: 並べた画面が見える時刻は、間隔が 0 なら前の画面の時刻と今の遅い方、他は前の画面の帰線 (時刻以前の最後) の `interval` 回後と次の帰線の遅い方 @test(sake_d3d11_core::object::chain::pacing::tests::frames_are_shown_in_order)
    pub fn push(&mut self, Frame { interval, now, period }: Frame) {
        let [last, ..] = self.0;
        let shown = if interval == 0 {
            last.max(now)
        } else {
            let next = (now / period).saturating_add(1);
            (last / period).saturating_add(u64::from(interval)).max(next).saturating_mul(period.get())
        };
        self.0.rotate_right(1);
        let [first, ..] = &mut self.0;
        *first = shown;
    }

    /// `back` 枚前の画面 (0 は一番新しい画面) が見える時刻。そこまで並んでいなければ 0。
    ///
    /// # 契約
    /// - 後: 覚える数を超える `back` は 0 @test(sake_d3d11_core::object::chain::pacing::tests::frames_are_shown_in_order)
    #[must_use]
    pub fn shown(&self, back: usize) -> u64 {
        self.0.get(back).copied().absent(Absent::PastEnd, 0)
    }
}
