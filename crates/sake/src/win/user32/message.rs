//! 一つのメッセージ (MSG) の形と時刻と、取り出すメッセージの選び方。

use super::{Hwnd, Point};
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

/// 一つのメッセージ (MSG の全て)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    /// 宛先のウィンドウ。0 ならスレッドへのメッセージ。
    pub hwnd: u32,
    /// 番号。
    pub message: u32,
    /// 引数。
    pub wparam: u32,
    /// 引数。
    pub lparam: u32,
    /// 投函した時刻 (GetTickCount の値)。
    pub time: TickCount,
    /// 投函したときのカーソルの位置 (画面の座標)。
    pub pt: Point,
}

impl Message {
    /// ゲストの MSG の大きさ (7 語)。
    pub const LEN: usize = 28;

    /// ゲストの MSG の形 (hwnd・message・wParam・lParam・time・pt.x・pt.y の 7 語)。
    ///
    /// # 契約
    /// - 後: hwnd・message・wParam・lParam・time・pt.x・pt.y の 7 語を小さい端で並べた 28 バイト @test(messages_round_trip_their_bytes)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; _])]
    pub fn to_bytes(self) -> [u8; Message::LEN] {
        let mut out = [0u8; Message::LEN];
        let words = [self.hwnd, self.message, self.wparam, self.lparam, self.time.get(), self.pt.x.cast_unsigned(), self.pt.y.cast_unsigned()];
        for (slot, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        out
    }

    /// ゲストの MSG を読む ([`Message::to_bytes`] の逆)。
    ///
    /// # 契約
    /// - 後: [`Message::to_bytes`] の逆 @test(messages_round_trip_their_bytes)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&[u8; _]) -> Message)]
    pub fn from_bytes(bytes: &[u8; Message::LEN]) -> Message {
        let mut words = [0u32; 7];
        for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*chunk);
        }
        let [hwnd, message, wparam, lparam, time, x, y] = words;
        Message { hwnd, message, wparam, lparam, time: TickCount::from_guest(time), pt: Point { x: x.cast_signed(), y: y.cast_signed() } }
    }
}

/// 番号の範囲 `(first, last)` が `message` を選ぶか。
///
/// # 契約
/// - 後: 上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @test(exhaustive_message_ranges)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn((u32, u32), u32) -> bool)]
pub const fn in_range((first, last): (u32, u32), message: u32) -> bool {
    if last == 0 {
        first <= message
    } else if first > last {
        message < last || first < message
    } else {
        first <= message && message <= last
    }
}

/// 取り出すメッセージの選び方 (GetMessageA・PeekMessageA の hwnd・first・last)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    /// 宛先。
    pub target: Target,
    /// 番号の範囲。上限 0 は上限なし、逆順は両端を含む区間の外側。`None` なら全て。
    pub range: Option<(u32, u32)>,
}

/// 取り出すメッセージの宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 全て (hwnd が NULL)。
    Any,
    /// スレッドへのメッセージだけ (hwnd が -1)。
    Thread,
    /// このウィンドウへのメッセージだけ。
    Window(Hwnd),
}

impl Filter {
    /// `first`・`last` から作る。両方 0 なら全ての番号。
    ///
    /// # 契約
    /// - 後: `first` と `last` が両方 0 なら全ての番号、他は指定した両端の順を保つ @test(exhaustive_message_ranges)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Target, u32, u32) -> Filter)]
    pub const fn new(target: Target, first: u32, last: u32) -> Filter {
        Filter { target, range: if first == 0 && last == 0 { None } else { Some((first, last)) } }
    }

    /// `hwnd` 宛ての `message` を選ぶか。
    ///
    /// # 契約
    /// - 後: 宛先と番号の範囲の両方に合うか。上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @test(exhaustive_message_ranges)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, u32) -> bool)]
    pub const fn accepts(&self, hwnd: u32, message: u32) -> bool {
        let target = match self.target {
            Target::Any => true,
            Target::Thread => hwnd == 0,
            Target::Window(window) => window.0 == hwnd,
        };
        let range = match self.range {
            None => true,
            Some(range) => in_range(range, message),
        };
        target && range
    }
}
