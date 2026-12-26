//! 数え上げと指標の計算の性質。指標は、時系列を定義どおりに一つずつ見直した遅い数え方と比べる。

use proptest::prelude::*;

use crate::capture::{Capture, matches};
use crate::event::{Gauge, Gauges, InputKind, Mark, Timed};
use crate::experience::{Experience, Spread};
use crate::jit::{Fallbacks, Stats, Tier};
use crate::profile::Names;
use crate::recorder::Allocated;
use crate::{Fallback, Frame, Gate, Guest, KomeOp, Phase};

/// `pattern` の先頭から一文字ずつ、`*` を空と一文字の両方に読んだ、定義どおりの当たり方。
fn covers(pattern: &[u8], text: &[u8]) -> bool {
    match (pattern.split_first(), text.split_first()) {
        (None, _) => text.is_empty(),
        (Some((b'*', after)), rest) => covers(after, text) || rest.is_some_and(|(_, rest)| covers(pattern, rest)),
        (Some((wanted, after)), Some((letter, rest))) => wanted == letter && covers(after, rest),
        (Some(_), None) => false,
    }
}

/// 仮想の時刻。
const fn at_ns(timed: &Timed) -> u64 {
    timed.at_ns
}

/// 実時間の時刻。
const fn wall_ns(timed: &Timed) -> u64 {
    timed.wall_ns
}

/// 時系列の出来事のうち、指標の使うもの。
fn mark() -> impl Strategy<Value = Mark> {
    let kind = prop::sample::select(vec![InputKind::Move, InputKind::ButtonDown, InputKind::ButtonUp, InputKind::Wheel, InputKind::KeyDown, InputKind::KeyUp, InputKind::Focus, InputKind::Ime, InputKind::Restore]);
    let gauges = (prop::sample::select(Gauge::ALL.to_vec()), 0..50u64, prop::sample::select(Gauge::ALL.to_vec()), 0..50u64);
    prop_oneof![
        3 => Just(Mark::Frame { window: 1, width: 2, height: 3 }),
        3 => kind.prop_map(Mark::Input),
        2 => (0..3u32).prop_map(|stream| Mark::SoundStarved { stream }),
        2 => (0..3u32).prop_map(|stream| Mark::Sound { stream, bytes: 4 }),
        2 => gauges.prop_map(|(one, first, other, second)| Mark::Gauges(Gauges::default().with(one, first).with(other, second))),
    ]
}

/// 起きた順の時系列 (仮想の時刻は戻らない)。
fn timeline() -> impl Strategy<Value = Vec<Timed>> {
    prop::collection::vec((0..20u64, 0..20u64, mark()), 0..30).prop_map(|steps| {
        let (mut at_ns, mut wall_ns) = (0u64, 0u64);
        steps
            .into_iter()
            .map(|(at, wall, mark)| {
                at_ns = at_ns.saturating_add(at);
                wall_ns = wall_ns.saturating_add(wall);
                Timed { wall_ns, at_ns, mark }
            })
            .collect()
    })
}

/// 出来事ごとに、後ろを初めから見て最初に当たる出来事までの時間。
fn waits(timeline: &[Timed], clock: fn(&Timed) -> u64, starts: impl Fn(&Mark) -> bool, ends: impl Fn(&Mark, &Mark) -> bool) -> (Vec<u64>, usize) {
    let mut found = Vec::new();
    let mut open = 0usize;
    for (index, start) in timeline.iter().enumerate().filter(|(_, timed)| starts(&timed.mark)) {
        match timeline[index..].iter().find(|timed| ends(&start.mark, &timed.mark)) {
            Some(end) => found.push(clock(end).saturating_sub(clock(start))),
            None => open = open.saturating_add(1),
        }
    }
    (found, open)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 型の当たり方は、一文字ずつの定義と同じ。
    #[test]
    fn a_pattern_covers_the_text_letter_by_letter(pattern in "[ab*]{0,6}", text in "[ab]{0,8}") {
        prop_assert_eq!(matches(&pattern, &text), covers(pattern.as_bytes(), text.as_bytes()));
    }

    /// 記録するのは、型のどれかに当たる API の、API ごとに上限までの呼び出し。
    #[test]
    fn a_capture_takes_each_matching_api_up_to_the_limit(patterns in prop::collection::vec("[ab*]{0,3}![ab*]{0,3}", 0..3), limit in 0..3u32, calls in prop::collection::vec(("[ab]{1,2}", "[ab]{1,2}"), 0..30)) {
        let mut capture = Capture::new(&patterns.join(" , "), limit);
        for (index, call) in calls.iter().enumerate() {
            let before = calls[..index].iter().filter(|earlier| *earlier == call).count();
            let full = format!("{}!{}", call.0, call.1);
            let wanted = patterns.iter().any(|pattern| covers(pattern.as_bytes(), full.as_bytes())) && before < usize::try_from(limit).unwrap();
            prop_assert_eq!(capture.take(&call.0, &call.1), wanted, "{}", index);
        }
    }

    /// 指標は、時系列を出来事ごとに後ろへ探した値と同じ。
    #[test]
    fn the_experience_matches_a_search_from_every_event(timeline in timeline()) {
        let found = Experience::of_timeline(&timeline);
        let is_frame = |mark: &Mark| matches!(mark, Mark::Frame { .. });
        let frames: Vec<&Timed> = timeline.iter().filter(|timed| is_frame(&timed.mark)).collect();
        prop_assert_eq!(found.frames, u64::try_from(frames.len()).unwrap());
        let clocks: [fn(&Timed) -> u64; 2] = [at_ns, wall_ns];
        for (gap, clock) in [found.frame_gap, found.frame_gap_wall].into_iter().zip(clocks) {
            let gaps: Vec<u64> = frames.windows(2).map(|pair| clock(pair[1]).saturating_sub(clock(pair[0]))).collect();
            prop_assert_eq!(gap, Spread::of(&gaps));
        }
        let pressed = |mark: &Mark| matches!(mark, Mark::Input(kind) if kind.answered());
        for (spread, clock) in [found.input_to_frame, found.input_to_frame_wall].into_iter().zip(clocks) {
            let (waited, open) = waits(&timeline, clock, pressed, |_, mark| is_frame(mark));
            prop_assert_eq!(spread, Spread::of(&waited));
            prop_assert_eq!(found.unanswered, u64::try_from(open).unwrap());
        }
        prop_assert_eq!(found.sound_starved, u64::try_from(timeline.iter().filter(|timed| matches!(timed.mark, Mark::SoundStarved { .. })).count()).unwrap());
        // 鳴る前に同じ出力がもう一度止まれば、後の止まりから数える。
        let mut gaps = Vec::new();
        for (index, start) in timeline.iter().enumerate() {
            let Mark::SoundStarved { stream } = start.mark else { continue };
            let next = timeline[index..].iter().skip(1).find(|timed| matches!(timed.mark, Mark::SoundStarved { stream: other } | Mark::Sound { stream: other, .. } if other == stream));
            if let Some(Timed { at_ns, mark: Mark::Sound { .. }, .. }) = next {
                gaps.push(at_ns.saturating_sub(start.at_ns));
            }
        }
        prop_assert_eq!(found.sound_gap, Spread::of(&gaps));
        let gauges: Vec<Gauges> = timeline.iter().filter_map(|timed| if let Mark::Gauges(gauges) = timed.mark { Some(gauges) } else { None }).collect();
        for gauge in Gauge::ALL {
            let values: Vec<u64> = gauges.iter().map(|gauges| gauges.get(gauge)).collect();
            prop_assert_eq!(found.peak.get(gauge), values.iter().copied().max().unwrap_or(0));
            prop_assert_eq!(found.growth.get(gauge), values.last().copied().unwrap_or(0).saturating_sub(values.first().copied().unwrap_or(0)));
        }
    }

    /// 数え上げの和は、どの欄も順に関わらず同じで、一つ足すと一つの欄だけが一つ増える。
    #[test]
    fn counts_add_up_in_any_order(whys in prop::collection::vec(prop::sample::select(vec![Fallback::Cold, Fallback::Unplaced, Fallback::Inside, Fallback::Short]), 0..20), at in 0..20usize) {
        let count = |whys: &[Fallback]| {
            let mut fallbacks = Fallbacks::default();
            for why in whys {
                fallbacks.add(*why);
            }
            Stats { fallbacks, compiled: u64::try_from(whys.len()).unwrap(), ..Stats::ZERO }
        };
        let (head, tail) = whys.split_at(at.min(whys.len()));
        prop_assert_eq!(count(head).plus(&count(tail)), count(&whys));
        prop_assert_eq!(count(tail).plus(&count(head)), count(&whys));
        let Fallbacks { cold, unplaced, inside, short } = count(&whys).fallbacks;
        let of = |wanted: Fallback| u64::try_from(whys.iter().filter(|why| **why == wanted).count()).unwrap();
        prop_assert_eq!([cold, unplaced, inside, short], [Fallback::Cold, Fallback::Unplaced, Fallback::Inside, Fallback::Short].map(of));
    }

    /// 確保の増えは、足した分に戻る。後の方が小さければ 0。
    #[test]
    fn allocations_since_undo_a_sum(count in 0..1_000u64, bytes in 0..1_000u64, more in 0..1_000u64, larger in 0..1_000u64) {
        let (one, other) = (Allocated { count, bytes }, Allocated { count: more, bytes: larger });
        prop_assert_eq!(one.plus(other).since(one), other);
        prop_assert_eq!(one.since(one.plus(other)), Allocated::default());
    }

    /// 文字から読んだ段は、その文字を書く。他の文字は段でない。
    #[test]
    fn a_tier_is_its_letter(letter in prop_oneof![any::<char>(), prop::char::range('a', 'z')]) {
        let tier = Tier::from_letter(letter);
        prop_assert_eq!(tier.map(Tier::letter), [Tier::Baseline, Tier::Optimized].map(Tier::letter).into_iter().find(|known| *known == letter));
    }

    /// 違う枠は、違う名前になる (区切りの文字を含まない)。
    #[test]
    fn different_frames_have_different_names(one in frame(), other in frame()) {
        let names = Names::default();
        prop_assert_eq!(names.label(one) == names.label(other), one == other);
        prop_assert!(!names.label(one).contains([';', '\t', '\n', '\r']));
    }
}

/// 枠。
fn frame() -> impl Strategy<Value = Frame> {
    let addr = || 0x40_0000..0x40_0008u32;
    prop_oneof![
        prop::sample::select(vec![Frame::Phase(Phase::Execute), Frame::Phase(Phase::Service), Frame::Kome(KomeOp::Advance), Frame::Gate(Gate::Attach)]),
        prop::sample::select(vec![Fallback::Cold, Fallback::Unplaced, Fallback::Inside, Fallback::Short]).prop_map(Frame::Fallback),
        prop::sample::select(vec![("user32", "PeekMessageA"), ("user32", "PeekMessageW"), ("gdi32", "PeekMessageA")]).prop_map(|(module, name)| Frame::Api { module, name }),
        addr().prop_map(|at| Frame::Guest(Guest::Entry(at))),
        addr().prop_map(|at| Frame::Guest(Guest::Called(at))),
        addr().prop_map(|at| Frame::Guest(Guest::Page(at))),
    ]
}
