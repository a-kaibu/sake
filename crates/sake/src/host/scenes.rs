//! 体験版の場面の台本の駆動: 決めた操作を入れ、Windows 実機の記録と同じ画面に着くかを見る。ネイティブのホスト
//! (`sake prof run --scenes`) と Node のホスト (node/stage.mjs) が同じ駆動を持つ。
//!
//! 台本は scripts/ci/trial_scenes.py が、体験版の台本と Windows の記録から作るテキスト (一行に一つ)。段の順や名前の重なりは
//! そこで確かめてある。
//!
//! ```text
//! same <違う升の色の差> <違う升の数> <差の和>       同じ画面とみなす境 (この値を超えなければ同じ)
//! wait <ミリ秒>
//! do <操作>                                         操作は click <x> <y> か key <仮想キー> <走査コード>
//! arrive <名前> <幅>x<高さ> <動かない間> <期限> <升の色の 16 進>
//! until <名前> <幅>x<高さ> <動かない間> <期限> <升の色の 16 進> <間隔> <操作>
//! ```
//!
//! 画面は 32x24 の升の平均の色で比べる。記録と同じ画面が見え、違う画面が「動かない間」見えなければ着いたとする。
//! 位置は最後に着いた画面のウィンドウの左上から数える (着く前は画面の左上から)。

use std::collections::{BTreeMap, VecDeque};

use kome::{Duration, Instant};

use super::{Frame, InputEvent, Pending, Scan, Vk};
use crate::end::End;
use crate::guest::host_len;

/// 升の並び。
const CELLS_X: u32 = 32;
const CELLS_Y: u32 = 24;
/// 升の色 (青・緑・赤) の数。
const COLORS: usize = 2304;
/// 押してから離すまで。
const HOLD: Duration = Duration::from_nanos(80_000_000);

/// 入れる操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// ウィンドウの中の位置を左のボタンで押して離す。
    Click { x: i32, y: i32 },
    /// キーを押して離す。
    Key { vk: Vk, scan: Scan },
}

/// 着く画面。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Goal {
    name: String,
    width: u32,
    height: u32,
    cells: Vec<u8>,
    still: Duration,
    within: Duration,
    /// 着くまで繰り返す操作とその間隔。
    every: Option<(Duration, Act)>,
}

/// 台本の一手。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Wait(Duration),
    Act(Act),
    Arrive(Goal),
}

/// 同じ画面とみなす境。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Same {
    gap: u8,
    cells: u32,
    total: u32,
}

/// 始めた一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Begun {
    at: Instant,
    /// 次に操作を繰り返す時刻。
    press: Option<Instant>,
    /// 記録と同じ画面のウィンドウと、同じになった時刻。
    held: Option<(u32, Instant)>,
}

/// 着いた画面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    /// 台本の画面の名前。
    pub name: String,
    /// 着いたと決めた時刻。
    pub at: Instant,
    /// 着いた画面。
    pub frame: Frame,
}

/// 台本の駆動の今。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stand {
    /// 一手を待っている (その一手の説明)。
    Waiting(String),
    /// 期限までに一手が終わらなかった (その一手の説明)。
    Late(String),
    /// 全ての手が終わった。
    Done,
}

/// 場面の台本の駆動。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Scenes {
    same: Same,
    steps: VecDeque<Step>,
    begun: Option<Begun>,
    late: bool,
    pending: Pending,
    /// ウィンドウごとの最後の画面と、それを見せた順。
    shown: BTreeMap<u32, Frame>,
    latest: Option<u32>,
    /// 操作の位置を数えるウィンドウの左上。
    origin: (i32, i32),
    arrivals: Vec<Arrival>,
}

/// 長さ `count` ミリ秒。
///
/// # 契約
/// - 後: `count` ミリ秒の長さ (u64 のナノ秒の上限で止まる) @test(a_program_plays_to_its_end)
///
/// 篩型で絞らない: ミリ秒はどの値でも (上限で止まる)
#[flux_rs::spec(fn(u64) -> Duration)]
const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}

/// 語を一つ読む。
///
/// # 契約
/// - 拒む: 語が無いか、`T` の値でなければ理由 @test(a_program_that_is_not_one_is_refused)
/// - 後: 次の語の値 @test(a_program_plays_to_its_end)
/// - 変える: words
/// - 失敗: 変えうる words — 読めない語も取る
fn word<'w, T: std::str::FromStr>(words: &mut impl Iterator<Item = &'w str>) -> Result<T, String> {
    let text = words.next().ok_or("語が足りない")?;
    text.parse().map_err(|_| format!("読めない値: {text}"))
}

/// 操作を読む。
///
/// # 契約
/// - 拒む: 操作の形でなければ理由 @test(a_program_that_is_not_one_is_refused)
/// - 後: 読んだ操作 @test(a_program_plays_to_its_end)
/// - 変える: words
/// - 失敗: 変えうる words — 読めない語も取る
fn act<'w>(words: &mut impl Iterator<Item = &'w str>) -> Result<Act, String> {
    match words.next() {
        Some("click") => Ok(Act::Click { x: word(words)?, y: word(words)? }),
        Some("key") => Ok(Act::Key { vk: Vk(word(words)?), scan: Scan { code: word(words)?, extended: false } }),
        other => Err(format!("操作でない: {}", other.unwrap_or_default())),
    }
}

/// 着く画面を読む (繰り返す操作は除く)。
///
/// # 契約
/// - 拒む: 形が違うか、升の色の数が違えば理由 @test(a_program_that_is_not_one_is_refused)
/// - 後: 読んだ画面 @test(a_program_plays_to_its_end)
/// - 変える: words
/// - 失敗: 変えうる words — 読めない語も取る
fn goal<'w>(words: &mut impl Iterator<Item = &'w str>) -> Result<Goal, String> {
    let name = word(words)?;
    let size: String = word(words)?;
    let (width, height) = size.split_once('x').ok_or("大きさでない")?;
    let (mut width, mut height) = (std::iter::once(width), std::iter::once(height));
    let (width, height) = (word(&mut width)?, word(&mut height)?);
    let (still, within) = (millis(word(words)?), millis(word(words)?));
    let hex: String = word(words)?;
    let cells = hex.as_bytes().chunks(2).map(|pair| std::str::from_utf8(pair).ok().and_then(|pair| u8::from_str_radix(pair, 16).ok()));
    let cells: Vec<u8> = cells.collect::<Option<_>>().ok_or("升の色が 16 進でない")?;
    if cells.len() != COLORS {
        return Err(format!("升の色の数が違う: {}", cells.len()));
    }
    Ok(Goal { name, width, height, cells, still, within, every: None })
}

/// 画面の升ごとの平均の色 (青・緑・赤、端数は切り捨て、上の行の左から)。
///
/// # 契約
/// - 拒む: 升より小さいか、画素の数が大きさと合わなければ `None` @test(cells_agree_with_the_recorder)
/// - 後: 升ごとの平均の色 @test(cells_agree_with_the_recorder)
///
/// 篩型で絞らない: 色はどの値でも (数は升の数だけ)
#[flux_rs::spec(fn(&Frame) -> Option<Vec<u8>>)]
fn cells(frame: &Frame) -> Option<Vec<u8>> {
    let stride = host_len(frame.width.checked_mul(4)?);
    if frame.width < CELLS_X || frame.height < CELLS_Y || frame.shown.bytes() != stride.checked_mul(host_len(frame.height))? {
        return None;
    }
    let edge = |at: u32, count: u32, size: u32| Some(host_len(u32::try_from(u64::from(at).checked_mul(u64::from(size))?.checked_div(u64::from(count))?).ok()?));
    let pixels = frame.shown.pixels();
    let rows: Vec<&[u8]> = pixels.chunks_exact(stride).collect();
    let mut colors = Vec::with_capacity(COLORS);
    for cy in 0..CELLS_Y {
        let band = rows.get(edge(cy, CELLS_Y, frame.height)?..edge(cy.saturating_add(1), CELLS_Y, frame.height)?)?;
        for cx in 0..CELLS_X {
            let (from, to) = (edge(cx, CELLS_X, frame.width)?.checked_mul(4)?, edge(cx.saturating_add(1), CELLS_X, frame.width)?.checked_mul(4)?);
            let (mut sums, mut count) = ([0_u64; 3], 0_u64);
            for row in band {
                for pixel in row.get(from..to)?.as_chunks::<4>().0 {
                    count = count.saturating_add(1);
                    for (sum, value) in sums.iter_mut().zip(pixel) {
                        *sum = sum.saturating_add(u64::from(*value));
                    }
                }
            }
            for sum in sums {
                colors.push(u8::try_from(sum.checked_div(count)?).ok()?);
            }
        }
    }
    Some(colors)
}

/// 二つの画面の升の、`gap` より違う升の数と、全ての差の和。
///
/// # 契約
/// - 後: 色のどれかが `gap` より違う升の数と、全ての色の差の和 @test(a_screen_is_the_same_within_the_limits)
///
/// 篩型で絞らない: 色はどの値でも
#[flux_rs::spec(fn(&[u8], &[u8], u8) -> (u32, u32))]
fn difference(a: &[u8], b: &[u8], gap: u8) -> (u32, u32) {
    let (mut bad, mut total) = (0_u32, 0_u32);
    for (a, b) in a.chunks(3).zip(b.chunks(3)) {
        let gaps = || a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
        if gaps().any(|found| found > gap) {
            bad = bad.saturating_add(1);
        }
        for found in gaps() {
            total = total.saturating_add(u32::from(found));
        }
    }
    (bad, total)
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
    /// - 後: 同じとみなす境を決めるか、一手を終わりに足す @test(a_program_plays_to_its_end)
    /// - 変える: self.same, self.steps
    /// - 失敗: 変えうる self.same, self.steps — 余分な語は足した後で見つける
    fn line(&mut self, text: &str) -> Result<(), String> {
        let mut words = text.split(' ');
        let words = &mut words;
        match words.next().unwrap_or_default() {
            "same" => self.same = Same { gap: word(words)?, cells: word(words)?, total: word(words)? },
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
        words.next().map_or(Ok(()), |extra| Err(format!("余分な語: {extra}")))
    }

    /// 画面 `frame` が `goal` の記録と同じか。
    ///
    /// # 契約
    /// - 後: 大きさが同じで、違う升の数と差の和が境を超えないか @test(a_screen_is_the_same_within_the_limits)
    fn matches(same: Same, goal: &Goal, frame: &Frame) -> bool {
        (frame.width, frame.height) == (goal.width, goal.height)
            && cells(frame).is_some_and(|colors| {
                let (bad, total) = difference(&colors, &goal.cells, same.gap);
                bad <= same.cells && total <= same.total
            })
    }

    /// 見せた画面を受け取る。
    ///
    /// # 契約
    /// - 後: ウィンドウの最後の画面を `frame` にし、着く画面を待っているなら、記録と同じになった時刻を覚えるか、違う画面なら忘れる @test(a_screen_that_does_not_hold_still_is_not_an_arrival)
    /// - 変える: self.shown, self.latest, self.begun
    pub fn frame(&mut self, frame: Frame) {
        if let Some(Step::Arrive(goal)) = self.steps.front()
            && let Some(begun) = self.begun.as_mut()
        {
            let holds = begun.held.is_some_and(|(window, _)| window == frame.window);
            match (Scenes::matches(self.same, goal, &frame), begun.held) {
                (true, None) => begun.held = Some((frame.window, frame.at)),
                (false, Some(_)) if holds => begun.held = None,
                (true, Some(_)) | (false, _) => {}
            }
        }
        self.latest = Some(frame.window);
        self.shown.insert(frame.window, frame);
    }

    /// 操作を時刻 `now` から入れる。
    ///
    /// # 契約
    /// - 後: 時刻 `now` に押し、80 ミリ秒の後に離す入力を積む (離す時刻が表せなければ積まない) @test(a_program_plays_to_its_end)
    /// - 変える: self.pending
    fn perform(&mut self, now: Instant, act: Act) {
        let Some(release) = now.checked_add(HOLD) else { return };
        match act {
            Act::Click { x, y } => self.pending.click((self.origin.0.saturating_add(x), self.origin.1.saturating_add(y)), now, release),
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
    /// - 変える: self.pending
    fn begin(&mut self, now: Instant) -> Begun {
        let mut begun = Begun { at: now, press: None, held: None };
        match self.steps.front() {
            Some(Step::Act(act)) => {
                let act = *act;
                self.perform(now, act);
            }
            Some(Step::Arrive(goal)) => {
                begun.press = goal.every.map(|_| now);
                // 閉じたウィンドウの画面も残るので、最後に見せたウィンドウだけを見る。
                let shown = self.latest.and_then(|window| self.shown.get(&window));
                begun.held = shown.filter(|frame| Scenes::matches(self.same, goal, frame)).map(|frame| (frame.window, now));
            }
            Some(Step::Wait(_)) | None => {}
        }
        begun
    }

    /// 始めた一手 `begun` が次に動く時刻。
    ///
    /// # 契約
    /// - 後: 待つ手と操作はその終わり、着く画面は、同じ画面が見えていれば着いたと決める時刻と期限の早い方、見えていなければ次の操作と期限の早い方。表せない時刻は最後の時刻 @test(a_program_plays_to_its_end) @test(a_late_screen_stops_the_run)
    fn due(step: &Step, begun: Begun) -> Instant {
        let after = |from: Instant, length| from.checked_add(length).unwrap_or(Instant::from_nanos(u64::MAX));
        match step {
            Step::Wait(length) => after(begun.at, *length),
            Step::Act(_) => after(begun.at, HOLD),
            Step::Arrive(goal) => {
                let next = begun.held.map(|(_, since)| after(since, goal.still)).or(begun.press);
                after(begun.at, goal.within).min(next.unwrap_or(Instant::from_nanos(u64::MAX)))
            }
        }
    }

    /// 台本を時刻 `now` まで進める。
    ///
    /// # 契約
    /// - 後: 時刻 `now` までに終わる手を順に終え、着いた画面を覚えて操作の位置の起点をそのウィンドウの左上にし、繰り返す操作を入れ、期限を過ぎた手があれば止める @test(a_program_plays_to_its_end) @test(a_late_screen_stops_the_run)
    /// - 変える: self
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
            let Some(step) = self.steps.front() else { return };
            if Scenes::due(step, begun) > now {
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
    /// - 変える: self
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
        let step = self.steps.front().filter(|_| !self.late).map(|step| self.begun.map_or(Instant::ZERO, |begun| Scenes::due(step, begun)));
        self.pending.next_due().into_iter().chain(step).min()
    }

    /// 台本が終わったか (止まったのも含む)。
    ///
    /// # 契約
    /// - 後: 全ての手を終えて入力も届け終えたか、期限を過ぎて止まったなら真 @test(a_program_plays_to_its_end) @test(a_late_screen_stops_the_run)
    #[must_use]
    pub fn ended(&self) -> bool {
        self.late || (self.steps.is_empty() && self.pending.is_empty())
    }

    /// 着いた画面 (着いた順)。
    ///
    /// # 契約
    /// - 後: 着いた画面を着いた順に @test(a_program_plays_to_its_end)
    #[must_use]
    ///
    /// 篩型で絞らない: 着いた画面の数はどの値でも
    #[flux_rs::spec(fn(&Self) -> &[Arrival])]
    pub fn arrivals(&self) -> &[Arrival] {
        &self.arrivals
    }

    /// 最後に見せた画面。
    ///
    /// # 契約
    /// - 拒む: まだ何も見せていなければ `None`
    /// - 後: 最後に見せたウィンドウの画面 @test(a_late_screen_stops_the_run)
    #[must_use]
    pub fn last(&self) -> Option<&Frame> {
        self.latest.and_then(|window| self.shown.get(&window))
    }

    /// 台本がどこにいるか。
    ///
    /// # 契約
    /// - 後: 全て終えたか、待っている手か、期限を過ぎた手。着く画面の説明は、最後に見せた画面との違い (違う升の数と差の和) を持つ @test(a_late_screen_stops_the_run) @test(a_program_plays_to_its_end)
    #[must_use]
    pub fn stand(&self) -> Stand {
        let about = match self.steps.front() {
            None => return Stand::Done,
            Some(Step::Wait(_)) => "wait".to_owned(),
            Some(Step::Act(_)) => "do".to_owned(),
            Some(Step::Arrive(goal)) => {
                let last = self.last().map_or_else(|| "画面が出ていない".to_owned(), |frame| match cells(frame) {
                    Some(colors) if (frame.width, frame.height) == (goal.width, goal.height) => {
                        let (bad, total) = difference(&colors, &goal.cells, self.same.gap);
                        format!("違う升 {bad} 差の和 {total}")
                    }
                    Some(_) | None => format!("大きさが違う {}x{}", frame.width, frame.height),
                });
                format!("arrive {} {last}", goal.name)
            }
        };
        if self.late { Stand::Late(about) } else { Stand::Waiting(about) }
    }

    /// 終わり方 `end` と命令の数 `steps` を添えた報告。scripts/ci/trial_stages.py が読む:
    ///
    /// ```text
    /// arrive <名前> <着いたミリ秒>
    /// done | late <待っていた手> | waiting <待っていた手>
    /// exited | stopped <終わり方>
    /// ```
    ///
    /// # 契約
    /// - 後: 着いた画面を着いた順に、台本がどこにいるか、ゲームが自分で終わったか @test(the_report_tells_arrivals_the_stand_and_the_end)
    ///
    /// 篩型で絞らない: 数はどの値でも (文に写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(&Self, &End, u64) -> String)]
    pub fn report(&self, end: &End, steps: u64) -> String {
        let mut lines: Vec<String> = self.arrivals.iter().map(|arrival| format!("arrive {} {}", arrival.name, arrival.at.nanos() / 1_000_000)).collect();
        lines.push(match self.stand() {
            Stand::Done => "done".to_owned(),
            Stand::Late(about) => format!("late {about}"),
            Stand::Waiting(about) => format!("waiting {about}"),
        });
        lines.push(if let End::Exited { .. } = end { "exited".to_owned() } else { format!("stopped {end:?} ({steps} 命令)") });
        lines.push(String::new());
        lines.join("\n")
    }
}
