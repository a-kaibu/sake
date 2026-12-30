//! 体験版の場面の台本の駆動: 決めた操作を入れ、Windows 実機の記録と同じ画面に着くかを見る。ネイティブのホスト
//! (`sake prof run --scenes`) と Node のホスト (node/stage.mjs) が同じ駆動を持つ。
//!
//! 台本は crates/sake-trials が、体験版の台本と Windows の記録から作るテキスト (一行に一つ)。段の順や名前の重なりは
//! そこで確かめてある。
//!
//! ```text
//! same <違う升の色の差> <違う升の数> <差の和>       同じ画面とみなす境 (この値を超えなければ同じ)
//! desktop <幅>x<高さ>                               ウィンドウのうち比べる所 (画面の外にはみ出した升は比べない。無ければ全ての升)
//! wait <ミリ秒>
//! do <操作>                                         操作は click <x> <y> か key <仮想キー> <走査コード>
//! arrive <名前> <幅>x<高さ> <動かない間> <期限> <升の色の 16 進>
//! until <名前> <幅>x<高さ> <動かない間> <期限> <升の色の 16 進> <間隔> <操作>
//! ```
//!
//! 画面は 32x24 の升の平均の色で比べる。記録と同じ画面が見え、違う画面が「動かない間」見えなければ着いたとする。
//! 位置は最後に着いた画面のウィンドウの左上から数える (着く前は画面の左上から)。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};
use std::collections::VecDeque;

use kome::{Duration, Instant};
use sake_raster::geom::{Point, Rect, Size};
use sake_raster::grid::{Difference, Grid, Part, Same};

use sake_host::{Frame, Border, InputEvent, Pending, Scan, Vk};
use std::fmt::Debug;
mod parts;
use parts::{Act, Goal, Step, Begun, millis, word, act, size, goal, cells};
pub use parts::{Arrival, Stand};
mod answer;
mod seen;

/// 押してから離すまで。
const HOLD: Duration = Duration::from_nanos(80_000_000);

/// 着く画面を待つ間、見せた画面を記録と比べる間隔 (記録する側 crates/sake-trials の撮る間隔と同じ)。間に見せた画面は、
/// 次に比べるまで塗らない。
const POLL: Duration = Duration::from_nanos(100_000_000);

/// 場面の台本の駆動。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Scenes {
    same: Same,
    /// 画面の大きさ。
    desktop: Option<(u32, u32)>,
    steps: VecDeque<Step>,
    begun: Option<Begun>,
    late: bool,
    pending: Pending,
    /// ウィンドウごとの最後の画面と、それを見せた順。
    shown: BTreeMap<u32, Frame>,
    latest: Option<u32>,
    /// ウィンドウごとの最後の枠。
    borders: BTreeMap<u32, Border>,
    /// 着く画面を待つ間に見せて、まだ記録と比べていない画面のウィンドウ。
    unseen: BTreeSet<u32>,
    /// 操作の位置を数えるウィンドウの左上。
    origin: (i32, i32),
    arrivals: Vec<Arrival>,
}

impl Scenes {
    /// 台本を読む。
    ///
    /// # Errors
    ///
    /// 台本の形でない行 (行の番号と理由)。
    ///
    /// # 契約
    /// - 拒む: 台本の形でない行、余分な語があれば、行の番号と理由 @test(a_program_that_is_not_one_is_refused)
    /// - 後: 時刻 0 から台本を始める駆動 @test(a_program_plays_to_its_end)
    pub fn read(text: &str) -> Result<Scenes, String> {
        let mut scenes = Scenes::default();
        for (line, text) in (1_usize..).zip(text.lines()) {
            scenes.line(text).map_err(|why| format!("{line} 行: {why}"))?;
        }
        Ok(scenes)
    }

    /// 台本の一行を足す。
    ///
    /// # 契約
    /// - 拒む: 台本の形でなければ理由 @test(a_program_that_is_not_one_is_refused)
    /// - 後: 同じとみなす境か画面の大きさを決めるか、一手を終わりに足す @test(a_program_plays_to_its_end)
    /// - 失敗: 変えうる self.same, self.desktop, self.steps — 余分な語は足した後で見つける
    fn line(&mut self, text: &str) -> Result<(), String> {
        let mut words = text.split(' ');
        let words = &mut words;
        match words.next().absent_default(Absent::Empty) {
            "same" => self.same = Same { gap: word(words)?, cells: word(words)?, total: word(words)? },
            "desktop" => self.desktop = Some(size(words)?),
            "wait" => self.steps.push_back(Step::Wait(millis(word(words)?))),
            "do" => self.steps.push_back(Step::Act(act(words)?)),
            "arrive" => self.steps.push_back(Step::Arrive(goal(words)?)),
            "until" => {
                let goal = goal(words)?;
                let every: std::num::NonZeroU64 = word(words)?;
                self.steps.push_back(Step::Arrive(Goal { every: Some((millis(every.get()), act(words)?)), ..goal }));
            }
            other => return Err(format!("知らない手: {other}")),
        }
        words.next().map(|extra| Err(format!("余分な語: {extra}"))).absent(Absent::Empty, Ok(()))
    }

    /// 前に比べてから間隔が過ぎていれば、まだ比べていない画面を記録と比べる。
    ///
    /// # 契約
    /// - 後: 時刻 `now` が次に比べてよい時刻の前なら何も変えない。他は印の付いたウィンドウの最後の画面を比べ、記録と同じになった時刻を覚えるか、違う画面なら忘れる。次に比べてよいのは間隔の後 @test(screens_between_looks_are_not_painted)
    fn look(&mut self, now: Instant) {
        let (Some(Step::Arrive(goal)), Some(begun)) = (self.steps.front(), self.begun.as_mut()) else { return };
        if self.unseen.is_empty() || now < begun.look {
            return;
        }
        for window in core::mem::take(&mut self.unseen) {
            let Some(frame) = self.shown.get(&window) else { continue };
            let holds = begun.held.is_some_and(|(held, _)| held == window);
            match (Scenes::matches(self.same, self.desktop, goal, frame), begun.held) {
                (true, None) => begun.held = Some((window, frame.at)),
                (false, Some(_)) if holds => begun.held = None,
                (true, Some(_)) | (false, _) => {}
            }
        }
        begun.look = now.checked_add(POLL).absent(Absent::OutOfRange, now);
    }

    /// 操作を時刻 `now` から入れる。
    ///
    /// # 契約
    /// - 後: 時刻 `now` に押し、80 ミリ秒の後に離す入力を積む (離す時刻が表せなければ積まない) @test(a_program_plays_to_its_end)
    fn perform(&mut self, now: Instant, act: Act) {
        let Some(release) = now.checked_add(HOLD) else { return };
        match act {
            Act::Click { x, y } => self.pending.click(sake_raster::geom::Point { x: self.origin.0.saturating_add(x), y: self.origin.1.saturating_add(y) }, now, release),
            Act::Restore => self.pending.add(now, InputEvent::Restore),
            Act::Key { vk, scan } => {
                self.pending.add(now, InputEvent::Key { vk, scan, down: true });
                self.pending.add(release, InputEvent::Key { vk, scan, down: false });
            }
        }
    }

    /// 頭の一手を時刻 `now` に始める。
    ///
    /// # 契約
    /// - 後: 一手を始めた時刻と、着く画面なら今見えている画面が同じかと、繰り返す操作の最初の時刻を決め、操作なら入れる @test(a_program_plays_to_its_end) @test(a_screen_already_shown_counts)
    fn begin(&mut self, now: Instant) -> Begun {
        let mut begun = Begun { at: now, press: None, held: None, look: now };
        self.unseen.clear();
        match self.steps.front() {
            Some(Step::Act(act)) => {
                let act = *act;
                self.perform(now, act);
            }
            Some(Step::Arrive(goal)) => {
                begun.press = goal.every.map(|_| now);
                // 閉じたウィンドウの画面も残るので、最後に見せたウィンドウだけを見る。
                let shown = self.latest.and_then(|window| self.shown.get(&window));
                begun.held = shown.filter(|frame| Scenes::matches(self.same, self.desktop, goal, frame)).map(|frame| (frame.window, now));
                if shown.is_some() {
                    begun.look = now.checked_add(POLL).absent(Absent::OutOfRange, now);
                }
            }
            Some(Step::Wait(_)) | None => {}
        }
        begun
    }

    /// 始めた一手 `begun` が次に動く時刻。
    ///
    /// # 契約
    /// - 後: 待つ手と操作はその終わり、着く画面は、同じ画面が見えていれば着いたと決める時刻と期限の早い方、見えていなければ次の操作と期限の早い方。比べていない画面があれば、比べる時刻までは着いたと決めない。表せない時刻は最後の時刻 @test(a_program_plays_to_its_end) @test(a_late_screen_stops_the_run)
    fn due(step: &Step, begun: Begun, unseen: bool) -> Instant {
        let after = |from: Instant, length| from.checked_add(length).absent(Absent::OutOfRange, Instant::from_nanos(u64::MAX));
        match step {
            Step::Wait(length) => after(begun.at, *length),
            Step::Act(_) => after(begun.at, HOLD),
            Step::Arrive(goal) => {
                let settled = begun.held.map(|(_, since)| after(since, goal.still));
                let next = match (settled, unseen) {
                    (Some(_), true) => Some(begun.look),
                    (Some(at), false) => Some(at),
                    (None, true) => Some(begun.press.map(|press| press.min(begun.look)).absent(Absent::Omitted, begun.look)),
                    (None, false) => begun.press,
                };
                after(begun.at, goal.within).min(next.absent(Absent::Omitted, Instant::from_nanos(u64::MAX)))
            }
        }
    }

    /// 台本を時刻 `now` まで進める。
    ///
    /// # 契約
    /// - 後: 時刻 `now` までに終わる手を順に終え、着いた画面を覚えて操作の位置の起点をそのウィンドウの左上にし、繰り返す操作を入れ、期限を過ぎた手があれば止める @test(a_program_plays_to_its_end) @test(a_late_screen_stops_the_run)
    fn advance(&mut self, now: Instant) {
        while !self.late {
            let begun = match self.begun {
                Some(begun) => begun,
                None if self.steps.is_empty() => return,
                None => {
                    let begun = self.begin(now);
                    *self.begun.insert(begun)
                }
            };
            self.look(now);
            let begun = self.begun.absent(Absent::Omitted, begun);
            let Some(step) = self.steps.front() else { return };
            if Scenes::due(step, begun, !self.unseen.is_empty()) > now {
                return;
            }
            match step {
                Step::Wait(_) | Step::Act(_) => {}
                Step::Arrive(goal) => {
                    let arrived = begun.held.filter(|(_, since)| since.checked_add(goal.still).is_some_and(|at| at <= now)).and_then(|(window, _)| self.shown.get(&window));
                    if let Some(frame) = arrived {
                        self.origin = (frame.left, frame.top);
                        self.arrivals.push(Arrival { name: goal.name.clone(), at: now, frame: frame.clone() });
                    } else if let (Some((every, act)), Some(at)) = (goal.every, begun.press)
                        && begun.at.checked_add(goal.within).is_some_and(|limit| at <= now && now < limit)
                    {
                        self.perform(now, act);
                        self.begun = Some(Begun { press: now.checked_add(every), ..begun });
                        continue;
                    } else {
                        self.late = true;
                        return;
                    }
                }
            }
            self.steps.pop_front();
            self.begun = None;
        }
    }

    /// 時刻 `now` までに届く入力を一つ。
    ///
    /// # 契約
    /// - 拒む: 台本を時刻 `now` まで進めても、届く入力が無ければ `None` @test(a_program_plays_to_its_end)
    /// - 後: 台本を時刻 `now` まで進め、届く一番早い入力を取り出す @test(a_program_plays_to_its_end)
    pub fn input(&mut self, now: Instant) -> Option<InputEvent> {
        self.advance(now);
        self.pending.take(now)
    }

    /// 台本が次に動く時刻。
    ///
    /// # 契約
    /// - 拒む: 台本が終わり、届ける入力も無ければ `None` @test(a_program_plays_to_its_end)
    /// - 後: 次の入力の時刻と、待っている手の次の時刻の早い方 (始めていない手はすぐ) @test(a_program_plays_to_its_end)
    #[must_use]
    pub fn next_input(&self) -> Option<Instant> {
        let step = self.steps.front().filter(|_| !self.late).map(|step| self.begun.map(|begun| Scenes::due(step, begun, !self.unseen.is_empty())).absent(Absent::Omitted, Instant::ZERO));
        self.pending.next_due().into_iter().chain(step).min()
    }
}
