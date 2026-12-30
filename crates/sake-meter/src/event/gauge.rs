//! 数える量の種類と、種類ごとの数。

use super::*;

/// 資源の量の種類 ([`Gauges`] の欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gauge {
    /// 開いているハンドルの数。
    Handles,
    /// kome のスレッドの数。
    Threads,
    /// kome のオブジェクトの数。
    Objects,
    /// kome の時計の数。
    Timers,
    /// 終わっていない I/O の数。
    Ios,
    /// ゲストのメモリの実体の数。
    Backings,
    /// ゲストのメモリの実体のバイト数。
    GuestBytes,
    /// 翻訳したブロックの数 (累計)。
    Translated,
    /// 捨てたブロックの数 (累計)。
    Invalidated,
    /// 翻訳したコードが実行した命令 (累計)。
    Compiled,
    /// 参照実行器が実行した命令 (累計)。
    Interpreted,
    /// 音の出力装置が鳴らすものを失って止まった回数 (累計)。
    SoundStarved,
}

/// 資源の量の種類の数。
pub const GAUGES: usize = 12;

impl Gauge {
    /// 全ての種類 (記録の欄の並び)。
    pub const ALL: [Gauge; GAUGES] = [
        Gauge::Handles,
        Gauge::Threads,
        Gauge::Objects,
        Gauge::Timers,
        Gauge::Ios,
        Gauge::Backings,
        Gauge::GuestBytes,
        Gauge::Translated,
        Gauge::Invalidated,
        Gauge::Compiled,
        Gauge::Interpreted,
        Gauge::SoundStarved,
    ];

    /// [`Gauge::ALL`] の中の位置と、書き出しに使う名前 (種類ごとに一か所で決める)。
    #[flux_rs::spec(fn(Gauge) -> (usize{v: v < 12}, &str))]
    const fn row(self) -> (usize, &'static str) {
        match self {
            Gauge::Handles => (0, "handles"),
            Gauge::Threads => (1, "threads"),
            Gauge::Objects => (2, "objects"),
            Gauge::Timers => (3, "timers"),
            Gauge::Ios => (4, "ios"),
            Gauge::Backings => (5, "backings"),
            Gauge::GuestBytes => (6, "guest_bytes"),
            Gauge::Translated => (7, "translated"),
            Gauge::Invalidated => (8, "invalidated"),
            Gauge::Compiled => (9, "compiled"),
            Gauge::Interpreted => (10, "interpreted"),
            Gauge::SoundStarved => (11, "sound_starved"),
        }
    }

    /// 書き出しに使う名前。
    ///
    /// # 契約
    /// - 後: 種類ごとに違う、空白と `=` を含まない名前 @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.row().1
    }

    /// [`Gauge::ALL`] の中の位置。
    ///
    /// # 契約
    /// - 後: ALL の中のこの種類の位置 @test(any_profile_is_read_back_as_written) @flux
    #[must_use]
    #[flux_rs::spec(fn(Gauge) -> usize{v: v < 12})]
    pub const fn index(self) -> usize {
        self.row().0
    }
}

/// ある時刻の資源の量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gauges([u64; GAUGES]);

impl Gauges {
    /// 種類 `gauge` の量。
    ///
    /// # 契約
    /// - 後: 種類 `gauge` の量 @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub fn get(&self, gauge: Gauge) -> u64 {
        self.0.get(gauge.index()).copied().absent(Absent::PastEnd, 0)
    }

    /// 種類 `gauge` の量を `value` にした量。
    ///
    /// # 契約
    /// - 後: 種類 `gauge` だけを `value` にした量 @test(any_profile_is_read_back_as_written)
    #[must_use]
    pub fn with(mut self, gauge: Gauge, value: u64) -> Gauges {
        if let Some(slot) = self.0.get_mut(gauge.index()) {
            *slot = value;
        }
        self
    }

    /// 欄ごとの大きい方。
    ///
    /// # 契約
    /// - 後: 欄ごとに `self` と `other` の大きい方 @test(the_experience_reports_peaks_and_gaps)
    #[must_use]
    pub fn max(self, other: Gauges) -> Gauges {
        let mut out = self;
        for gauge in Gauge::ALL {
            out = out.with(gauge, self.get(gauge).max(other.get(gauge)));
        }
        out
    }
}
