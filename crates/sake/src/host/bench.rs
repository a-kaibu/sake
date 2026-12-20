//! ベンチの台本の駆動: ゲストの出す `BENCH-WAIT <番号> <何>` の行を読み、クリックを入力として返す。
//!
//! masu のベンチ (tests/bench/scenario.mjs) と同じ手順: クリックを待ち始めた行から 100 ms
//! (`idle` なら 3 秒) の後に、ポインタをクライアントの (640, 600) (選択肢 `choice` なら (640, 430)) へ
//! 動かして左のボタンを押し、50 ms の後に離す。クライアントの位置は最後に見せた画面の左上。
//! `BENCH-END` の行で台本が終わり、ホストは実行を止める ([`crate::host::Control::halted`]。masu の
//! ベンチも `BENCH-END` で測り終える)。行はどの区切りで届いても同じに読む。ネイティブのホストと Node の
//! ホストが同じ駆動を持つ。

use kome::{Duration, Instant};

use super::{Button, Frame, InputEvent, Pending};

/// クリックを待ち始めた行の頭。
const WAIT: &[u8] = b"BENCH-WAIT ";
/// 台本の終わりの行。
const END: &[u8] = b"BENCH-END";
/// クリックの位置 (クライアントの座標)。選択肢はその縦の位置。
const CLICK: (i32, i32) = (640, 600);
const CHOICE_Y: i32 = 430;
/// 待ち始めてからクリックまでと、押してから離すまでの時間 (ミリ秒)。
const BEFORE: u64 = 100;
const IDLE: u64 = 3000;
const HOLD: u64 = 50;
/// 一行の長さの上限 (超えた分は捨てて、次の改行から読み直す)。
const LINE: usize = 4096;

/// ベンチの台本の駆動。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Driver {
    /// 改行の来ていない行の頭。
    line: Vec<u8>,
    /// 長すぎて捨てている行の途中か。
    skipping: bool,
    /// 最後に見せた画面のクライアントの左上。
    left: i32,
    top: i32,
    /// まだ届けていないクリック。
    pending: Pending,
    /// `BENCH-END` の行を読んだか。
    ended: bool,
}

/// ミリ秒の長さ。
///
/// # 契約
/// - 後: `count` ミリ秒 (u64 のナノ秒の上限で止まる) @test(a_wait_line_clicks_after_its_delay_at_the_client_point)
///
/// 篩型で絞らない: ミリ秒はどの値でも (Duration へ写すだけ)
#[flux_rs::spec(fn(u64) -> Duration)]
const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}

impl Driver {
    /// 見せた画面のクライアントの左上を覚える。
    ///
    /// # 契約
    /// - 後: 次のクリックの位置の起点を `frame` の左上にする @test(a_wait_line_clicks_after_its_delay_at_the_client_point)
    /// - 変える: self.left, self.top
    pub const fn frame(&mut self, frame: &Frame) {
        self.left = frame.left;
        self.top = frame.top;
    }

    /// ゲストの書いた文字を読む。`BENCH-WAIT` の行が終われば、クリックを積む。
    ///
    /// # 契約
    /// - 後: 改行で終わった `BENCH-WAIT <番号> [何]` の行ごとに、時刻 `now` から 100 ms (`idle` は 3 秒) の後の移動と押し、その 50 ms の後の離しを積む。他の行と、4096 バイトを超える行は読み捨てる @test(any_split_of_the_output_gives_the_same_clicks)
    /// - 変える: self.line, self.skipping, self.pending, self.ended
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Instant, &[u8]))]
    pub fn write(&mut self, now: Instant, bytes: &[u8]) {
        for &byte in bytes {
            if byte == b'\n' {
                if !self.skipping {
                    let line = std::mem::take(&mut self.line);
                    self.wait_line(now, &line);
                }
                self.line.clear();
                self.skipping = false;
            } else if self.line.len() >= LINE {
                self.line.clear();
                self.skipping = true;
            } else if !self.skipping {
                self.line.push(byte);
            }
        }
    }

    /// 一行を読み、`BENCH-WAIT` ならクリックを積む。
    ///
    /// # 契約
    /// - 前: `line` は改行を含まない
    /// - 後: `BENCH-WAIT <番号> [何]` (末尾の CR は除く) ならクリックを積み、`BENCH-END` なら終わったことにする。他は何もしない @test(a_wait_line_clicks_after_its_delay_at_the_client_point) @test(the_command_ends_a_bench_run_at_its_end_line)
    /// - 変える: self.pending, self.ended
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&mut Self, Instant, &[u8]))]
    fn wait_line(&mut self, now: Instant, line: &[u8]) {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line == END {
            self.ended = true;
            return;
        }
        let Some(rest) = line.strip_prefix(WAIT) else { return };
        let mut words = rest.split(|byte| *byte == b' ');
        let number = words.next().unwrap_or_default();
        if number.is_empty() || !number.iter().all(u8::is_ascii_digit) {
            return;
        }
        let what = words.next().unwrap_or_default();
        let delay = if what == b"idle" { IDLE } else { BEFORE };
        let y = if what == b"choice" { CHOICE_Y } else { CLICK.1 };
        let (Some(press), Some(release)) = (now.checked_add(millis(delay)), now.checked_add(millis(delay.saturating_add(HOLD)))) else { return };
        let (x, y) = (self.left.saturating_add(CLICK.0), self.top.saturating_add(y));
        self.pending.add(press, InputEvent::Move { x, y });
        self.pending.add(press, InputEvent::Button { button: Button::Left, down: true });
        self.pending.add(release, InputEvent::Button { button: Button::Left, down: false });
    }

    /// 時刻 `now` までに届くクリックの出来事を一つ。
    ///
    /// # 契約
    /// - 拒む: 時刻 `now` までに届く出来事が無ければ `None` で何も変えない
    /// - 後: 時刻 `now` までに届く一番早い出来事を取り出す @test(a_wait_line_clicks_after_its_delay_at_the_client_point)
    /// - 変える: self.pending
    /// - 失敗: 何も変えない @test(a_wait_line_clicks_after_its_delay_at_the_client_point)
    pub fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.pending.take(now)
    }

    /// 次のクリックの出来事の時刻。
    ///
    /// # 契約
    /// - 拒む: 積んだ出来事が無ければ `None`
    /// - 後: 次の出来事の時刻 @test(a_wait_line_clicks_after_its_delay_at_the_client_point)
    #[must_use]
    pub fn next_input(&self) -> Option<Instant> {
        self.pending.next_due()
    }

    /// `BENCH-END` の行を読んだか (台本が終わった)。
    ///
    /// # 契約
    /// - 後: 改行で終わった `BENCH-END` の行を読んだなら真 @test(the_command_ends_a_bench_run_at_its_end_line)
    #[must_use]
    pub const fn ended(&self) -> bool {
        self.ended
    }

    /// 積んだクリックの出来事 (届く順)。
    ///
    /// # 契約
    /// - 後: まだ届けていない出来事と時刻 (届く順) @test(any_split_of_the_output_gives_the_same_clicks)
    #[must_use]
    pub const fn pending(&self) -> &Pending {
        &self.pending
    }
}
