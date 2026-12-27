//! 一つのメッセージ (MSG) の値と、32 ビットと 64 ビットの並び。引数はどちらの幅でも 64 ビットで持つ。

use kome::Instant;
use sake_geom::Point;
use sake_kernel32_core::ticks::tick_count_millis;
use sake_save::Save;
use sake_win64::types::{Kind, Lost, narrow_word, widen_word};
use sake_winapi::word::Word;

#[cfg(test)]
mod tests;

/// MSG の time と TIMERPROC の dwTime (GetTickCount の時計のミリ秒の下位 32 ビット)。
///
/// 時計の割り込みの格子で 15 か 16 ずつ進む。Windows のメッセージの時刻は GetTickCount の値で、取り出した直後の
/// GetTickCount より先にならない (guest/msgtime.golden)。timeGetTime の 1 ミリ秒の時計とは型で分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct TickCount(u32);

impl TickCount {
    /// 時刻 `now` の GetTickCount の値。
    ///
    /// # 契約
    /// - 後: 時刻 `now` の GetTickCount の値 (32 ビットで回る) @test(tick_counts_never_run_ahead_and_step_with_the_clock)
    #[must_use]
    pub const fn at(now: Instant) -> Self {
        let [b0, b1, b2, b3, ..] = tick_count_millis(now).to_le_bytes();
        Self(u32::from_le_bytes([b0, b1, b2, b3]))
    }

    /// ゲストが渡した MSG の time の語 (DispatchMessage などに渡された構造の値)。
    #[must_use]
    pub const fn from_guest(word: u32) -> Self {
        Self(word)
    }

    /// ミリ秒の語。
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// 一つのメッセージ (MSG の全て)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Msg {
    /// 宛先のウィンドウ。0 ならスレッドへのメッセージ。
    #[save(1)]
    pub hwnd: u32,
    /// 番号。
    #[save(2)]
    pub message: u32,
    /// 一つ目の引数。
    #[save(3)]
    pub wparam: u64,
    /// 二つ目の引数。
    #[save(4)]
    pub lparam: u64,
    /// 投函した時刻 (GetTickCount の値)。
    #[save(5)]
    pub time: TickCount,
    /// 投函したときのカーソルの位置 (画面の座標)。
    #[save(6)]
    pub pt: Point<i32>,
}

/// 32 ビットの呼び出し先へ渡せる引数の下の語。値が符号なしの語にも符号つきの語にも収まらなければ理由。
///
/// # 契約
/// - 後: 上の 32 ビットが 0 か、下の語の符号を広げた形なら下の語 @test(narrowed_words_keep_their_values)
pub fn narrow(value: u64) -> Result<u32, Lost> {
    match narrow_word(Kind::Unsigned, value) {
        Err(Lost::Large(_)) => narrow_word(Kind::Signed, value),
        unsigned => unsigned,
    }
}

/// 32 ビットの LPARAM `value` を語にする。LPARAM は符号つきなので、64 ビットのプログラムには符号を広げて見える。
///
/// # 契約
/// - 後: 下の 32 ビットは `value`、上は符号ビットの繰り返し @test(narrowed_words_keep_their_values)
#[must_use]
pub fn signed(value: u32) -> u64 {
    widen_word(Kind::Signed, value)
}

impl Msg {
    /// 32 ビットの MSG の大きさ (7 語)。
    pub const NARROW_LEN: usize = 28;
    /// 64 ビットの MSG の大きさ (欄を 8 バイトに揃える)。
    pub const WIDE_LEN: usize = 48;

    /// 幅 `width` の MSG の大きさ。
    #[must_use]
    pub const fn len(width: Word) -> usize {
        match width {
            Word::Narrow => Self::NARROW_LEN,
            Word::Wide => Self::WIDE_LEN,
        }
    }

    /// 幅 `width` のプログラムに渡す MSG の形。32 ビットの並びの引数は下の語、64 ビットの並びのハンドルは符号を広げる。
    ///
    /// # 契約
    /// - 後: [`Msg::from_bytes`] で読み戻せる (32 ビットの並びは引数の下の語) @test(messages_round_trip_their_bytes)
    #[must_use]
    pub fn to_bytes(self, width: Word) -> Vec<u8> {
        let hwnd = i64::from(self.hwnd.cast_signed()).cast_unsigned();
        let time = u64::from(self.time.get());
        let x = u64::from(self.pt.x.cast_unsigned());
        let y = u64::from(self.pt.y.cast_unsigned());
        let (fields, size): ([(u64, usize); 8], usize) = match width {
            Word::Narrow => ([(u64::from(self.hwnd), 4), (u64::from(self.message), 4), (self.wparam, 4), (self.lparam, 4), (time, 4), (x, 4), (y, 4), (0, 0)], Self::NARROW_LEN),
            Word::Wide => ([(hwnd, 8), (u64::from(self.message), 8), (self.wparam, 8), (self.lparam, 8), (time, 4), (x, 4), (y, 4), (0, 4)], Self::WIDE_LEN),
        };
        let mut out = Vec::with_capacity(size);
        for (value, bytes) in fields {
            out.extend(value.to_le_bytes().into_iter().take(bytes));
        }
        out
    }

    /// 幅 `width` のプログラムの MSG を読む。長さが違うか、64 ビットの HWND がハンドルの形でなければ `None`。
    ///
    /// # 契約
    /// - 後: [`Msg::to_bytes`] の逆 @test(messages_round_trip_their_bytes)
    #[must_use]
    pub fn from_bytes(width: Word, bytes: &[u8]) -> Option<Self> {
        if bytes.len() != Self::len(width) {
            return None;
        }
        let field = |offset: usize, size: usize| bytes.get(offset..offset.saturating_add(size)).map(|field| field.iter().rev().fold(0, |value: u64, byte| (value << 8) | u64::from(*byte)));
        let word = |offset: usize| field(offset, 4).and_then(|value| u32::try_from(value).ok());
        let (hwnd, message, wparam, lparam, time, x, y) = match width {
            Word::Narrow => (word(0)?, word(4)?, field(8, 4)?, signed(word(12)?), word(16)?, word(20)?, word(24)?),
            Word::Wide => (narrow(field(0, 8)?).ok()?, word(8)?, field(16, 8)?, field(24, 8)?, word(32)?, word(36)?, word(40)?),
        };
        Some(Self { hwnd, message, wparam, lparam, time: TickCount::from_guest(time), pt: Point { x: x.cast_signed(), y: y.cast_signed() } })
    }
}
