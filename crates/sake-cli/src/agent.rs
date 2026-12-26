//! `sake agent <実行ファイル>`: 画面を文字の木で読み、部品を名指しで押す。画面の絵は使わない。
//!
//! 標準入力の一行が一つの命令で、答えは標準出力に書き、`.` だけの行で終わる。ゲストの標準出力は標準エラーへ出る。
//! 時計は仮想の時刻で、命令を受けるたびにゲストが次の入力を待つまで ([`Rest::Settled`]) 進めるので、待ち時間を置かなくてよく、
//! 同じ命令の列は同じ実行になる。
//!
//! - `tree`: 画面の木 ([`sake_scene::Scene`])。
//! - `click <名指し>`: 部品を押して、その後の木。名指しは `#65540`・`button "OK"`・`"OK"` ([`Selector`])。
//! - `type <文字>`: フォーカスのある入力欄のキャレットの所に文字を打って、その後の木。入力欄は `click` でフォーカスを移して、押した
//!   所 (中央) にキャレットを置く。打てるのは ASCII の印字できる文字で、行の残りがそのまま文字になる。
//! - `wait <ミリ秒>`: 仮想の時刻を進めて、その後の木。
//! - `quit`: やめる。
//!
//! 実行を始めた所でも木を一つ書く。ゲストが終われば `exited <終了コード>` を書いて終わる。

use std::io::{BufRead, Write};

use kome::{Duration, Instant};
use sake::host::{Button, Clock, InputEvent, Transfers};
use sake::run::{Options, Pause, Program, Reference, Requests, Slice, Wait};
use sake::session::{Advanced, Ended, Flow, Started};
use sake_host_native::NativeHost;
use sake_scene::{Miss, Reach, Selector};
use sake_windows::Session;

/// `count` ミリ秒 (u64 のナノ秒の上限で止まる)。
const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}

type Running = Session<NativeHost, Reference>;

/// 一度に進める命令の数。
const SLICE: u64 = 1_000_000;
/// 次の出来事がこれより先なら、ゲストは入力を待っている (Edit のキャレットの点滅の 530 ミリ秒より短い)。
const QUIET: Duration = millis(500);
/// 一つの命令で進める仮想の時刻の上限。短いタイマを回し続けるアプリは落ち着かないので、ここで答える。
const PATIENCE: Duration = millis(10_000);
/// 押してから離すまでの仮想の時刻。
const HELD: Duration = millis(50);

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

/// `time` の `span` 後。
const fn after(time: Instant, span: Duration) -> Instant {
    Instant::from_nanos(time.nanos().saturating_add(span.nanos()))
}

/// ゲストが入力を待つまで (`until` があれば、その時刻を過ぎてから) 進める。真偽は落ち着いたか。
fn settle(mut session: Running, until: Instant) -> Result<(Running, bool), Box<Ended<NativeHost>>> {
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

/// 一行の命令。
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Tree,
    Click(Selector),
    Type(Vec<u16>),
    Wait(Duration),
    Quit,
}

fn parse(line: &str) -> Result<Line, String> {
    // 打つ文字は、前後の空白も打つ。
    if let Some(text) = line.trim_start().strip_prefix("type ") {
        return typed(text);
    }
    let line = line.trim();
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    match (word, rest.trim()) {
        ("tree", "") => Ok(Line::Tree),
        ("quit", "") => Ok(Line::Quit),
        ("click", target) => target.parse().map(Line::Click).map_err(|_| format!("名指しを読めない: {target} (#65540・button \"OK\"・\"OK\")")),
        ("wait", time) => time.parse().map(|count| Line::Wait(millis(count))).map_err(|error| format!("ミリ秒の値 {time}: {error}")),
        _ => Err(format!("知らない命令: {line} (tree・click <名指し>・type <文字>・wait <ミリ秒>・quit)")),
    }
}

/// `type` の命令の文字。
fn typed(text: &str) -> Result<Line, String> {
    if text.chars().all(|letter| letter == ' ' || letter.is_ascii_graphic()) {
        Ok(Line::Type(text.encode_utf16().collect()))
    } else {
        Err(format!("打てるのは ASCII の印字できる文字: {text:?}"))
    }
}

/// `units` の文字を打つ入力を積む。
fn strike(session: &mut Running, units: &[u16]) -> Result<(), String> {
    let now = session.status().time;
    let mut events = units.iter().flat_map(|&unit| [true, false].map(|down| InputEvent::Text { unit, down }));
    events.try_for_each(|event| session.input(now, event).map_err(|refused| format!("入力を渡せない: {refused:?}")))
}

/// `selector` の部品を押す入力を積む。
fn click(session: &mut Running, selector: &Selector) -> Result<(), String> {
    let scene = session.scene();
    let element = scene.find(selector).map_err(|miss| match miss {
        Miss::Nothing => format!("{selector} に合う部品が無い"),
        Miss::Several(ids) => format!("{selector} に合う部品が複数ある: {}", ids.iter().map(|id| format!("#{}", id.0)).collect::<Vec<_>>().join(" ")),
    })?;
    let point = match element.reach {
        Reach::At(point) => point,
        Reach::Covered => return Err(format!("{selector} は別のウィンドウに隠れている")),
        Reach::OffScreen => return Err(format!("{selector} は画面の外にある")),
        Reach::Disabled => return Err(format!("{selector} は使えない状態")),
        Reach::Inert => return Err(format!("{selector} は押せる部品でない")),
    };
    let now = session.status().time;
    let events = [
        (now, InputEvent::Move { x: point.x, y: point.y }),
        (now, InputEvent::Button { button: Button::Left, down: true }),
        (after(now, HELD), InputEvent::Button { button: Button::Left, down: false }),
    ];
    events.into_iter().try_for_each(|(at, event)| session.input(at, event).map_err(|refused| format!("入力を渡せない: {refused:?}")))
}

/// `program` を `host` で始め、`commands` の命令に `answers` で答える。
///
/// # Errors
///
/// 命令を読めないか、答えを書けない。
pub(crate) fn serve(host: NativeHost, program: Program<'_>, options: Options, commands: impl BufRead, mut answers: impl Write) -> std::io::Result<Option<Ended<NativeHost>>> {
    let session = match Session::start(host, Reference, program, options, Flow::default()) {
        Started::Running(session) => session,
        Started::Ended(ended) => return report(&mut answers, ended),
    };
    let (mut session, settled) = match settle(session, Instant::ZERO) {
        Ok(settled) => settled,
        Err(ended) => return report(&mut answers, *ended),
    };
    show(&mut answers, &mut session, settled)?;
    for line in commands.lines() {
        let until = match parse(&line?) {
            Ok(Line::Quit) => break,
            Ok(Line::Tree) => Ok(None),
            Ok(Line::Click(selector)) => click(&mut session, &selector).map(|()| Some(Instant::ZERO)),
            Ok(Line::Type(units)) => strike(&mut session, &units).map(|()| Some(Instant::ZERO)),
            Ok(Line::Wait(span)) => Ok(Some(after(session.status().time, span))),
            Err(message) => Err(message),
        };
        match until {
            Err(message) => {
                writeln!(answers, "error: {message}\n.")?;
                answers.flush()?;
            }
            Ok(None) => show(&mut answers, &mut session, true)?,
            Ok(Some(until)) => {
                let (next, settled) = match settle(session, until) {
                    Ok(settled) => settled,
                    Err(ended) => return report(&mut answers, *ended),
                };
                session = next;
                show(&mut answers, &mut session, settled)?;
            }
        }
    }
    let _cancelled = session.cancel();
    Ok(None)
}

/// 画面の木を一つ書く。
fn show(answers: &mut impl Write, session: &mut Running, settled: bool) -> std::io::Result<()> {
    if !settled {
        writeln!(answers, "busy")?;
    }
    write!(answers, "{}", session.scene())?;
    writeln!(answers, ".")?;
    answers.flush()
}

/// 終わった実行を書いて返す。
fn report(answers: &mut impl Write, ended: Ended<NativeHost>) -> std::io::Result<Option<Ended<NativeHost>>> {
    let end = &ended.outcome.end;
    if let sake::end::End::Exited { code, .. } = end {
        writeln!(answers, "exited {code}\n.")?;
    } else {
        writeln!(answers, "stopped {end:?}\n.")?;
    }
    answers.flush()?;
    Ok(Some(ended))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Instant {
        Instant::from_nanos(millis.saturating_mul(1_000_000))
    }

    #[test]
    fn a_far_timer_is_settled_and_a_near_one_is_waited_for() {
        let idle = |until| Pause::Idle { until, host: Requests::Settled };
        assert_eq!(rest(idle(None), at(10), 0, at(0)), Rest::Settled);
        assert_eq!(rest(idle(Some(at(540))), at(10), 0, at(0)), Rest::Settled);
        assert_eq!(rest(idle(Some(at(26))), at(10), 0, at(0)), Rest::Sleep(at(26)));
        assert_eq!(rest(idle(Some(at(5_000))), at(10), 1, at(0)), Rest::Sleep(at(5_000)));
        assert_eq!(rest(idle(Some(at(10_020))), at(10_001), 0, at(0)), Rest::Busy);
        assert_eq!(rest(Pause::Budget, at(10), 0, at(0)), Rest::Run);
    }

    #[test]
    fn lines_are_read() {
        assert_eq!(parse(" tree "), Ok(Line::Tree));
        assert_eq!(parse("click button \"OK\""), Ok(Line::Click(Selector::Named { role: Some("button".to_owned()), name: "OK".into() })));
        assert_eq!(parse("click #7"), Ok(Line::Click(Selector::Id(sake_scene::Id(7)))));
        assert_eq!(parse("wait 20"), Ok(Line::Wait(millis(20))));
        assert_eq!(parse("type  a b "), Ok(Line::Type(" a b ".encode_utf16().collect())));
        assert!(parse("type あ").is_err());
        assert!(parse("click").is_err());
        assert!(parse("tree x").is_err());
    }
}
