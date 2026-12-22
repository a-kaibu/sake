//! メッセージの時刻 (GetTickCount の時計)。

use kome::Instant;

/// MSG の time と TIMERPROC の dwTime (GetTickCount の時計のミリ秒の下位 32 ビット)。
///
/// 時計の割り込みの格子で 15 か 16 ずつ進む。Windows のメッセージの時刻は GetTickCount の値で、取り出した直後の
/// GetTickCount より先にならない (guest/msgtime.golden)。timeGetTime の 1 ミリ秒の時計とは型で分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickCount(u32);

impl TickCount {
    /// 時刻 `now` の GetTickCount の値。
    ///
    /// # 契約
    /// - 後: 時刻 `now` の GetTickCount の値 (32 ビットで回る) @test(sake::guests msgtime::the_default_host_matches_windows) @test(tick_counts_never_run_ahead_and_step_with_the_clock)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (時計の格子へ切り捨てるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Instant) -> TickCount)]
    pub const fn at(now: Instant) -> TickCount {
        let [b0, b1, b2, b3, ..] = crate::win::winmm::timer::tick_count_millis(now).to_le_bytes();
        TickCount(u32::from_le_bytes([b0, b1, b2, b3]))
    }

    /// ゲストが渡した MSG の time の語 (DispatchMessage などに渡された構造の値)。
    ///
    /// # 契約
    /// - 後: 語 `word` をそのまま持つ時刻 @test(messages_round_trip_their_bytes)
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストが書く)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> TickCount)]
    pub const fn from_guest(word: u32) -> TickCount {
        TickCount(word)
    }

    /// ミリ秒の語。
    ///
    /// # 契約
    /// - 後: 持つミリ秒の語 @test(messages_round_trip_their_bytes)
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[must_use]
    #[flux_rs::spec(fn(TickCount) -> u32)]
    pub const fn get(self) -> u32 {
        self.0
    }
}
