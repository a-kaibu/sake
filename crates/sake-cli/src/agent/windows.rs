//! Windows の実行を、エージェントの読む画面にする。

use kome::{Duration, Instant};
use sake::host::{Button, Clock, InputEvent, Scan, Transfers, Vk};
use sake::run::{Options, Pause, Program, Reference, Requests, Slice, Wait};
use sake::session::{Advanced, Ended, Flow, Started};
use sake_host_native::NativeHost;
use sake_scene::keys::Chord;
use sake_scene::{Id, Scene};
use sake_windows::Session;

use super::{Press, Screen, after, millis};

/// 一度に進める命令の数。
const SLICE: u64 = 1_000_000;
/// 次の出来事がこれより先なら、ゲストは入力を待っている (Edit のキャレットの点滅の 530 ミリ秒より短い)。
const QUIET: Duration = millis(500);
/// 一つの命令で進める仮想の時刻の上限。短いタイマを回し続けるアプリは落ち着かないので、ここで答える。
const PATIENCE: Duration = millis(10_000);
/// 押してから離すまでの仮想の時刻。
const HELD: Duration = millis(50);

/// 実行中の Windows のプログラム。
pub(crate) struct Running(Session<NativeHost, Reference>);

mod keys;

use keys::strokes;

/// 区切りで返った実行を、次にどうするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rest {
    /// 入力を待っている。
    Settled,
    /// 落ち着かないまま [`PATIENCE`] が過ぎた。
    Busy,
    /// そのまま進める。
    Run,
    /// 時計をこの時刻にしてから進める。
    Sleep(Instant),
    /// 記憶域の終端を待ってから進める。
    Await(Option<Instant>),
}

/// 時刻 `now` に `pause` で返り、渡していない入力が `inputs` 個ある実行を、次にどうするか。`since` は命令を受けた時刻。
const fn rest(pause: Pause, now: Instant, inputs: usize, since: Instant) -> Rest {
    if now.nanos().saturating_sub(since.nanos()) > PATIENCE.nanos() {
        return Rest::Busy;
    }
    match pause {
        Pause::Budget | Pause::Backlog => Rest::Run,
        Pause::Idle { until, host: Requests::Unannounced } => Rest::Await(until),
        Pause::Idle { until, host: Requests::Settled } => quiet(until, now, inputs),
    }
}

/// ホストへの頼みの無い実行が `until` の時限を待っている。渡していない入力があるか、時限が [`QUIET`] 以内なら進める。
const fn quiet(until: Option<Instant>, now: Instant, inputs: usize) -> Rest {
    let Some(until) = until else { return Rest::Settled };
    if inputs > 0 || until.nanos() <= now.nanos().saturating_add(QUIET.nanos()) { Rest::Sleep(until) } else { Rest::Settled }
}

/// ゲストが入力を待つまで (`until` があれば、その時刻を過ぎてから) 進める。真偽は落ち着いたか。
fn settle(mut session: Session<NativeHost, Reference>, until: Instant) -> Result<(Session<NativeHost, Reference>, bool), Box<Ended<NativeHost>>> {
    let since = session.status().time.max(until);
    loop {
        let (mut paused, pause) = match session.advance(Slice { steps: SLICE, wait: Wait::Return }) {
            Advanced::Ended(ended) => return Err(Box::new(ended)),
            Advanced::Paused(paused, pause) => (paused, pause),
        };
        // 画面の絵と音は使わない。
        while paused.output().is_some() {}
        let status = paused.status();
        match rest(pause, status.time, status.inputs, since) {
            Rest::Run => {}
            Rest::Sleep(at) => paused.host_mut().sleep_until(at),
            Rest::Await(at) => paused.host_mut().await_ready(at),
            Rest::Settled => {
                if status.time >= until {
                    return Ok((paused, true));
                }
                paused.host_mut().sleep_until(until);
            }
            Rest::Busy => return Ok((paused, false)),
        }
        session = paused;
    }
}

/// ゲストを `host` で始める。始める前に終われば、その終わり。
pub(crate) fn start(host: NativeHost, program: Program<'_>, options: Options) -> Result<Running, Box<Ended<NativeHost>>> {
    match Session::start(host, Reference, program, options, Flow::default()) {
        Started::Running(session) => Ok(Running(session)),
        Started::Ended(ended) => Err(Box::new(ended)),
    }
}

impl Screen for Running {
    type Ended = Ended<NativeHost>;

    fn scene(&mut self) -> Scene {
        self.0.scene()
    }

    fn now(&self) -> Instant {
        self.0.status().time
    }

    fn click(&mut self, on: Press) -> Result<(), String> {
        let Press::At(point) = on else { return Err("Windows の部品は点で押す".to_owned()) };
        let now = self.now();
        let events = [
            (now, InputEvent::Move { x: point.x, y: point.y }),
            (now, InputEvent::Button { button: Button::Left, down: true }),
            (after(now, HELD), InputEvent::Button { button: Button::Left, down: false }),
        ];
        events.into_iter().try_for_each(|(at, event)| self.0.input(at, event).map_err(|refused| format!("入力を渡せない: {refused:?}")))
    }

    fn choose(&mut self, downs: u32) -> Result<(), String> {
        const DOWN: (u8, Scan) = (0x28, Scan { code: 0x50, extended: true });
        const ENTER: (u8, Scan) = (0x0D, Scan { code: 0x1C, extended: false });
        let now = self.now();
        let keys = (0..downs).map(|_| DOWN).chain([ENTER]);
        let mut events = keys.flat_map(|(vk, scan)| [true, false].map(|down| InputEvent::Key { vk: Vk(vk), scan, down }));
        events.try_for_each(|event| self.0.input(now, event).map_err(|refused| format!("入力を渡せない: {refused:?}")))
    }

    fn type_text(&mut self, units: &[u16]) -> Result<(), String> {
        let now = self.now();
        let mut events = units.iter().flat_map(|&unit| [true, false].map(|down| InputEvent::Text { unit, down }));
        events.try_for_each(|event| self.0.input(now, event).map_err(|refused| format!("入力を渡せない: {refused:?}")))
    }

    fn key(&mut self, chord: Chord) -> Result<(), String> {
        let now = self.now();
        let events = strokes(chord)?;
        events.into_iter().try_for_each(|(vk, scan, down)| self.0.input(now, InputEvent::Key { vk, scan, down }).map_err(|refused| format!("入力を渡せない: {refused:?}")))
    }

    fn set(&mut self, _: Id, _: &[u16]) -> Result<(), String> {
        Err("Windows の画面の欄は置き換えられない (click して type で打つ)".to_owned())
    }

    fn settle(self, until: Instant) -> Result<(Running, bool), Box<Ended<NativeHost>>> {
        settle(self.0, until).map(|(session, settled)| (Running(session), settled))
    }

    fn close(self) {
        let _cancelled = self.0.cancel();
    }

    fn ending(ended: &Ended<NativeHost>) -> String {
        let end = &ended.outcome.end;
        if let sake::end::End::Exited { code, .. } = end { format!("exited {code}") } else { format!("stopped {end:?}") }
    }

    fn status(ended: &Ended<NativeHost>) -> u8 {
        if let sake::end::End::Exited { code, .. } = &ended.outcome.end { code.to_le_bytes()[0] } else { crate::NOT_EXITED }
    }
}

#[cfg(test)]
mod tests;
