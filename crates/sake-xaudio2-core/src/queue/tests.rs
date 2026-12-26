//! 待ち行列の拍を、使う標本を一つずつ並べた台本と比べる。

use proptest::collection::vec;
use proptest::prelude::*;
use sake_save::{read, write};

use super::{Asked, Buffer, Event, Flush, Full, Joining, Place, Region, SourceQueue};
use crate::pace::{Pace, Walk};
use crate::units::{Context, Frames, Rate, Ratio, SampleData};

/// 標本の番地の間隔 (バッファごとに違う番地にする)。
const APART: u32 = 1 << 20;

/// 一つのバッファの頼み。
#[derive(Clone, Copy, Debug)]
struct Plan {
    frames: u32,
    asked: Asked,
    last: bool,
    /// 他のスレッドが足すか。その拍の後で使えるようになる。
    later: bool,
    /// どの拍の前に足すか。
    pass: usize,
}

/// 台本の一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Start(usize),
    Sample(usize, u32),
    Loop(usize),
    End(usize),
    Stream,
}

/// 範囲の頼み方の通りに、使う標本と知らせを並べたもの。
fn script(at: usize, plan: &Plan) -> Vec<Line> {
    let Asked { begin, length, loop_begin, loop_length, loops } = plan.asked;
    let end = if length == 0 { plan.frames } else { begin.saturating_add(length) };
    let turn = if loop_length == 0 { end } else { loop_begin.saturating_add(loop_length) };
    let mut lines = vec![Line::Start(at)];
    let mut from = begin;
    for _ in 0..loops {
        lines.extend((from..turn).map(|frame| Line::Sample(at, frame)));
        lines.push(Line::Loop(at));
        from = loop_begin;
    }
    lines.extend((from..end).map(|frame| Line::Sample(at, frame)));
    lines.push(Line::End(at));
    if plan.last {
        lines.push(Line::Stream);
    }
    lines
}

/// 番号 `at` のバッファ。
fn buffer(at: usize, plan: &Plan) -> Option<Buffer> {
    let number = u32::try_from(at).unwrap();
    let place = if plan.last { Place::Last } else { Place::Middle };
    Some(Buffer::new(SampleData(number.saturating_mul(APART)), Context(number), place, Region::new(Frames(plan.frames), plan.asked)?))
}

/// 任意の頼み (範囲の正しいもの)。
fn plan() -> impl Strategy<Value = Plan> {
    (1..300u32, any::<bool>(), any::<bool>(), 0..6usize, 0..4u32)
        .prop_flat_map(|(frames, last, later, pass, loops)| (Just((frames, last, later, pass, loops)), 0..frames, 0..frames, 0..=frames, 0..=frames))
        .prop_filter_map("範囲", |((frames, last, later, pass, loops), begin, loop_begin, length, loop_length)| {
            let (loop_begin, loop_length) = if loops == 0 { (0, 0) } else { (loop_begin, loop_length) };
            let plan = Plan { frames, asked: Asked { begin, length, loop_begin, loop_length, loops }, last, later, pass };
            buffer(0, &plan).map(|_| plan)
        })
}

/// 任意の声の進み。
fn pace() -> impl Strategy<Value = Pace> {
    (1_000..=200_000u32, 0.1f32..4.0).prop_map(|(rate, ratio)| Pace::new(Rate::new(rate).unwrap(), Ratio::new(ratio).unwrap(), Rate::DEFAULT, Frames(480), Walk::Single))
}

/// 知らせの値の番号。
fn number(context: Context) -> usize {
    usize::try_from(context.0).unwrap()
}

proptest! {
    /// 拍をまたいでも、使う標本と知らせは台本の順の通りで、拍は要る標本が尽きるか、バッファが尽きるまで使う。どの出来事の間でも保存して続けられる。
    #[test]
    fn passes_follow_the_list_of_samples(mut plans in vec(plan(), 0..6), pace in pace()) {
        plans.sort_by_key(|plan| plan.pass);
        let mut queue = SourceQueue::new();
        let (mut waiting, mut played) = (Vec::new(), 0u64);
        for pass in 0..12 {
            for (at, plan) in plans.iter().enumerate().filter(|(_, plan)| plan.later && plan.pass.checked_add(1) == Some(pass)) {
                queue.join();
                waiting.extend(script(at, plan));
            }
            for (at, plan) in plans.iter().enumerate().filter(|(_, plan)| plan.pass == pass) {
                prop_assert_eq!(queue.submit(buffer(at, plan).unwrap(), if plan.later { Joining::Later } else { Joining::Now }), Ok(()));
                if !plan.later {
                    waiting.extend(script(at, plan));
                }
            }
            let need = pace.need(queue.position).0;
            let ready = waiting.iter().filter(|line| matches!(line, Line::Sample(..))).count();
            queue.begin(pace, 1);
            prop_assert_eq!(queue.advance(), Event::PassStart(Frames(need.saturating_sub(u32::try_from(ready).unwrap()))));
            let mut used = 0;
            loop {
                queue = read(&write(&queue)).unwrap();
                let lines = match queue.advance() {
                    Event::PassEnd(served) => {
                        let ready = used.min(need);
                        prop_assert_eq!(served, Frames(ready));
                        break;
                    }
                    Event::Take(span) => {
                        let at = usize::try_from(span.data.0 / APART).unwrap();
                        prop_assert!(span.frames != Frames(0));
                        used = span.frames.0.saturating_add(used);
                        played = u64::from(span.frames.0).saturating_add(played);
                        (span.first.0..span.first.0.saturating_add(span.frames.0)).map(|frame| Line::Sample(at, frame)).collect()
                    }
                    Event::BufferStart(context) => vec![Line::Start(number(context))],
                    Event::BufferEnd(context) => vec![Line::End(number(context))],
                    Event::LoopEnd(context) => vec![Line::Loop(number(context))],
                    Event::StreamEnd => {
                        played = 0;
                        vec![Line::Stream]
                    }
                    event @ (Event::PassStart(_) | Event::Rest) => return Err(TestCaseError::fail(format!("{event:?}"))),
                };
                prop_assert!(waiting.starts_with(&lines), "{:?} の次に {:?}", waiting.first(), lines);
                waiting.drain(..lines.len());
            }
            prop_assert_eq!(queue.advance(), Event::Rest);
            prop_assert!(used == need || waiting.is_empty());
            prop_assert!(waiting.is_empty() || matches!(waiting[0], Line::Start(_) | Line::Sample(..)));
            prop_assert_eq!(queue.played(), played);
            // 待ちも、鳴らし残しも、端数の位置も無い待ち行列だけが、眠ってよい。
            prop_assert!(queue.queued() == 0 || !queue.starved());
            prop_assert!(queue.queued() != 0 || used != 0 || need == 0 || queue.starved());
            let later = plans.iter().any(|plan| plan.later && plan.pass == pass);
            prop_assert_eq!(queue.queued() == 0, waiting.is_empty() && !later);
        }
    }

    /// 掃き出しは、鳴らしている声の鳴らし始めたバッファだけを残し、古い順に外す。
    #[test]
    fn flushes_keep_only_the_playing_buffer(count in 0..6usize, begun: bool, running: bool) {
        let plan = Plan { frames: 1000, asked: Asked::default(), last: false, later: false, pass: 0 };
        let mut queue = SourceQueue::new();
        for at in 0..count {
            prop_assert_eq!(queue.submit(buffer(at, &plan).unwrap(), Joining::Now), Ok(()));
        }
        if begun {
            queue.begin(Pace::new(Rate::DEFAULT, Ratio::ONE, Rate::DEFAULT, Frames(480), Walk::Single), 1);
            while queue.advance() != Event::Rest {}
        }
        let flush = if running { Flush::Waiting } else { Flush::All };
        let gone: Vec<usize> = std::iter::from_fn(|| queue.dropped(flush)).map(number).collect();
        let kept = usize::from(begun && running && count != 0);
        prop_assert_eq!(gone, (kept..count).collect::<Vec<_>>());
        prop_assert_eq!(usize::try_from(queue.queued()).unwrap(), kept);
    }
}

/// `queue` の一回の拍の出来事。
fn pass(queue: &mut SourceQueue) -> Vec<Event> {
    queue.begin(Pace::new(Rate::DEFAULT, Ratio::ONE, Rate::DEFAULT, Frames(480), Walk::Single), 1);
    std::iter::from_fn(|| Some(queue.advance()).filter(|event| *event != Event::Rest)).collect()
}

/// 終わりの無い繰り返しは 480 標本ずつ続き、ExitLoop の後は残りだけを鳴らして終わる。まだ鳴らし始めていないバッファには ExitLoop が効かない。
#[test]
fn endless_loops_stop_after_exit() {
    let asked = Asked { loops: 255, ..Asked::default() };
    let mut queue = SourceQueue::new();
    let loops = Plan { frames: 480, asked, last: true, later: false, pass: 0 };
    assert_eq!(queue.submit(buffer(0, &loops).unwrap(), Joining::Now), Ok(()));
    let span = Event::Take(super::Span { data: SampleData(0), first: Frames(0), frames: Frames(480) });
    queue.exit_loop();
    let first = [Event::PassStart(Frames(0)), Event::BufferStart(Context(0)), span, Event::LoopEnd(Context(0)), Event::PassEnd(Frames(480))];
    assert_eq!(pass(&mut queue), first);
    for _ in 0..300 {
        assert_eq!(pass(&mut queue), [Event::PassStart(Frames(0)), span, Event::LoopEnd(Context(0)), Event::PassEnd(Frames(480))]);
    }
    assert_eq!(queue.played(), 301 * 480);
    queue.exit_loop();
    assert_eq!(pass(&mut queue), [Event::PassStart(Frames(0)), span, Event::BufferEnd(Context(0)), Event::StreamEnd, Event::PassEnd(Frames(480))]);
    assert_eq!((queue.played(), queue.queued(), queue.starved()), (0, 0, true));
    assert_eq!(pass(&mut queue), [Event::PassStart(Frames(480)), Event::PassEnd(Frames(0))]);
}

/// Discontinuity は、列の終わりのバッファだけを流れの最後にする。
#[test]
fn marks_end_the_stream_after_the_newest_buffer() {
    let plan = Plan { frames: 100, asked: Asked::default(), last: false, later: false, pass: 0 };
    let mut queue = SourceQueue::new();
    queue.mark();
    for at in 0..2 {
        assert_eq!(queue.submit(buffer(at, &plan).unwrap(), Joining::Now), Ok(()));
    }
    queue.mark();
    assert_eq!(queue.current(), Context(0));
    let events = pass(&mut queue);
    assert_eq!(events.iter().filter(|event| **event == Event::StreamEnd).count(), 1);
    assert_eq!(events.iter().rev().nth(1), Some(&Event::StreamEnd));
}

/// 使えるようになる前のバッファは、数には入るが、拍でも掃き出しでも使われない。
#[test]
fn waiting_buffers_are_only_counted() {
    let plan = Plan { frames: 100, asked: Asked::default(), last: false, later: true, pass: 0 };
    let mut queue = SourceQueue::new();
    assert_eq!(queue.submit(buffer(7, &plan).unwrap(), Joining::Later), Ok(()));
    assert_eq!((queue.queued(), queue.current(), queue.dropped(Flush::All)), (1, Context(7), None));
    assert_eq!(pass(&mut queue), [Event::PassStart(Frames(480)), Event::PassEnd(Frames(0))]);
    assert_eq!(queue.submit(buffer(8, &plan).unwrap(), Joining::Now), Ok(()));
    assert_eq!(pass(&mut queue).get(1), Some(&Event::BufferStart(Context(8))));
    queue.join();
    assert_eq!(pass(&mut queue).get(1), Some(&Event::BufferStart(Context(7))));
    queue.join();
    assert_eq!(queue.queued(), 0);
}

/// 65 個目のバッファは断る。
#[test]
fn the_sixty_fifth_buffer_is_refused() {
    let plan = Plan { frames: 1, asked: Asked::default(), last: false, later: false, pass: 0 };
    let mut queue = SourceQueue::new();
    for at in 0..64 {
        assert_eq!(queue.submit(buffer(at, &plan).unwrap(), Joining::Now), Ok(()));
    }
    assert_eq!(queue.submit(buffer(64, &plan).unwrap(), Joining::Now), Err(Full));
    assert_eq!(queue.queued(), 64);
}

/// 断る範囲 (guest/xaudioset.golden の submit の行と同じ決まり)。
#[test]
fn wrong_regions_are_refused() {
    let region = |begin, length, loop_begin, loop_length, loops| Region::new(Frames(100), Asked { begin, length, loop_begin, loop_length, loops }).is_some();
    assert!(region(0, 0, 0, 0, 0) && region(99, 1, 0, 0, 0) && region(10, 50, 5, 20, 254) && region(0, 0, 0, 0, 255));
    assert!(!region(100, 0, 0, 0, 0) && !region(99, 2, 0, 0, 0) && !region(1, u32::MAX, 0, 0, 0));
    assert!(!region(0, 0, 1, 0, 0) && !region(0, 0, 0, 1, 0));
    assert!(!region(0, 0, 0, 0, 256) && !region(0, 50, 40, 11, 1) && !region(0, 50, 50, 0, 1) && !region(30, 50, 10, 20, 1) && !region(0, 0, 1, u32::MAX, 1));
}

/// ADPCM の拍 (`grain` 標本ずつ使う) の、出す標本の数と足りない数。
fn blocks(queue: &mut SourceQueue, grain: u32) -> (u32, u32) {
    queue.begin(Pace::new(Rate::DEFAULT, Ratio::ONE, Rate::DEFAULT, Frames(480), Walk::Mono16), grain);
    let Event::PassStart(Frames(missing)) = queue.advance() else { panic!("pass") };
    loop {
        if let Event::PassEnd(Frames(served)) = queue.advance() {
            assert_eq!(queue.advance(), Event::Rest);
            return (served, missing);
        }
    }
}

/// `frames` 標本のバッファを足す。
fn put(queue: &mut SourceQueue, frames: u32) {
    let plan = Plan { frames, asked: Asked::default(), last: false, later: false, pass: 0 };
    assert_eq!(queue.submit(buffer(0, &plan).unwrap(), Joining::Now), Ok(()));
}

/// 128 標本のブロックの声は、足りない分をブロックの数に切り上げて使い、残りを次の拍に出す。使うバッファの無くなった拍は残りを捨てる
/// (guest/xaudioadpcm.golden の one・five・eight・late)。
#[test]
fn blocks_are_used_whole() {
    for (count, served) in [(1, vec![128]), (5, vec![480, 160]), (8, vec![480, 480]), (12, vec![480, 480, 480])] {
        let mut queue = SourceQueue::new();
        put(&mut queue, count * 128);
        for wanted in served {
            assert_eq!(blocks(&mut queue, 128).0, wanted, "{count}");
        }
        // 12 ブロックは残りが 96 標本あるので、足りないのは 3 ブロック。
        assert_eq!(blocks(&mut queue, 128), (0, if count == 12 { 384 } else { 512 }), "{count}");
        assert!(queue.starved());
        put(&mut queue, 6 * 128);
        assert_eq!(blocks(&mut queue, 128), (480, 0));
        assert_eq!(queue.held(), 32);
    }
}

/// 残りが拍の要る数を越えていても、使うバッファが無ければ何も出さない (guest/xaudioadpcmt.golden の前に測った 24000 Hz の 512 標本の
/// ブロック)。
#[test]
fn leftovers_need_a_buffer() {
    let mut queue = SourceQueue::new();
    queue.begin(Pace::new(Rate::new(24_000).unwrap(), Ratio::ONE, Rate::DEFAULT, Frames(480), Walk::Mono16), 512);
    put(&mut queue, 512);
    let mut served = Vec::new();
    for _ in 0..2 {
        while queue.advance() != Event::Rest {}
        served.push(queue.held());
        queue.begin(Pace::new(Rate::new(24_000).unwrap(), Ratio::ONE, Rate::DEFAULT, Frames(480), Walk::Mono16), 512);
    }
    assert_eq!(served[1], 0);
}
