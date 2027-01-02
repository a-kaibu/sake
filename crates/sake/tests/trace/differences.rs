//! 記録と違う再生を見つける。

use proptest::prelude::*;
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost};
use sake::host::{Browser, Page, PagePlace, PageView, StorageError};
use sake::run::{Options, Reference};
use sake_trace::{Event, ReplayError, SoundKey, text};
use sake_trace as trace;
use sake_testkit::{AUDIO, EXIT_DURING_READ, GUI, HEADLESS};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits as CacheLimits, Translator};
use sake_wasmi::{Block, Wasmi};
use crate::tools::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// 記録からやり取りを一つ消すと、再生は食い違いを見つける。ただし重複した終端の通知
    /// (ランタイムが捨てる) を消した記録は、重複の無いホストの正しい記録なので再生できる。
    #[test]
    fn a_removed_event_is_found(behavior in behaviors(), at in any::<prop::sample::Index>()) {
        let (_, mut trace) = record(HEADLESS, behavior, Options::default());
        let at = at.index(trace.events.len());
        let removed = trace.events.remove(at);
        let duplicate = matches!(&removed, Event::Poll { finished: Some(polled), .. }
            if trace.events.iter().any(|event| matches!(event, Event::Poll { finished: Some(other), .. } if other == polled)));
        match sake_windows::trace::replay(&trace, &mut Reference, HEADLESS, Options::default()) {
            Ok(_) => prop_assert!(duplicate, "消した {removed:?} を見つけなかった"),
            Err(error) => prop_assert!(matches!(error, ReplayError::Diverged(_)), "{error:?}"),
        }
    }
}

#[test]
fn a_changed_answer_is_found() {
    let (_, trace) = record(HEADLESS, Behavior { chunk: Some(5), ..Behavior::default() }, Options::default());
    let read = trace.events.iter().position(|event| matches!(event, Event::Poll { finished: Some(polled), .. } if !polled.data.is_empty())).unwrap();
    let mut changed = trace;
    if let Some(Event::Poll { finished: Some(polled), .. }) = changed.events.get_mut(read) {
        polled.data[0] ^= 1;
    }
    // ゲストが読んだ内容は出力に出るので、出力の書き込みで食い違う。
    assert!(matches!(sake_windows::trace::replay(&changed, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::Diverged(_))));
}

/// 翻訳する実行器で記録した、画面と音を出す実行は、同じ識別の実行器でテキストを通して同じに再生できる。
/// 参照実行器や、段の選び方かコードキャッシュの上限の違う実行器での再生は、実行する前に拒む。
#[test]
fn a_translated_run_replays_only_with_the_same_executor() {
    let translator = |profile| sake_jit::Jit(Translator::<Wasmi, Block>::new(Wasmi::new().unwrap(), profile, CacheLimits::DEFAULT));
    for (exe, output) in [(GUI, "画面"), (AUDIO, "音")] {
        let (outcome, trace, _) = sake_windows::trace::record(FakeHost::new(Behavior::default()), &mut translator(TargetProfile::OPTIMIZING), exe, Options::default());
        assert!(trace.events.iter().any(|event| matches!(event, Event::Frame(_) | Event::Sound(_))), "{output}を記録していない");
        let parsed = text::parse(&text::write(&trace)).unwrap();
        assert_eq!(parsed, trace);
        assert_eq!(sake_windows::trace::replay(&parsed, &mut translator(TargetProfile::OPTIMIZING), exe, Options::default()), Ok(outcome));
        assert!(matches!(sake_windows::trace::replay(&parsed, &mut Reference, exe, Options::default()), Err(ReplayError::Executor(_))));
        assert!(matches!(sake_windows::trace::replay(&parsed, &mut translator(TargetProfile::BASELINE), exe, Options::default()), Err(ReplayError::Executor(_))));
        let small = CacheLimits { blocks: 7, ..CacheLimits::DEFAULT };
        let mut other = sake_jit::Jit(Translator::<Wasmi, Block>::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, small));
        assert!(matches!(sake_windows::trace::replay(&parsed, &mut other, exe, Options::default()), Err(ReplayError::Executor(_))));
    }
}

/// 記録した画面か音の一つ (画素・PCM・時刻・形式) を変えると、再生はちょうどその位置で食い違う。
#[test]
fn a_changed_frame_or_sound_is_found() {
    for exe in [GUI, AUDIO] {
        let (_, trace, _) = sake_windows::trace::record(FakeHost::new(Behavior::default()), &mut Reference, exe, Options::default());
        let outputs: Vec<usize> = (0..trace.events.len()).filter(|&at| matches!(trace.events.get(at), Some(Event::Frame(_) | Event::Sound(_)))).collect();
        assert!(!outputs.is_empty());
        let picks = [outputs.first(), outputs.get(outputs.len() / 2), outputs.last()];
        for &at in picks.into_iter().flatten() {
            let mut changed = trace.clone();
            match changed.events.get_mut(at) {
                Some(Event::Frame(frame)) => frame.pixels[0] ^= 1,
                Some(Event::Sound(sound)) => alter(sound),
                other => panic!("出力でない {other:?}"),
            }
            match sake_windows::trace::replay(&changed, &mut Reference, exe, Options::default()) {
                Err(ReplayError::Diverged(divergence)) => assert_eq!(divergence.index, at, "{divergence:?}"),
                other => panic!("{at} の変更を見つけなかった: {other:?}"),
            }
            let mut moved = trace.clone();
            match moved.events.get_mut(at) {
                Some(Event::Frame(frame)) => frame.at = later(frame.at),
                Some(Event::Sound(sound)) => {
                    let Some(at) = played_at(sound) else { continue };
                    *at = later(*at);
                }
                other => panic!("出力でない {other:?}"),
            }
            assert!(matches!(sake_windows::trace::replay(&moved, &mut Reference, exe, Options::default()), Err(ReplayError::Diverged(divergence)) if divergence.index == at));
        }
    }
}

/// HTML の部品の変化は、記録のテキストを通しても同じに再生され、一つでも変えるとちょうどその位置で食い違う。
#[test]
fn a_changed_page_is_found() {
    let view = PageView(0x1_0002);
    let place = PagePlace { left: -3, top: 14, width: 461, height: 198, shown: false };
    let pages = [
        Page::Open { view, place },
        Page::Load { view, at: kome::Instant::from_nanos(5), html: b"<html></html>".to_vec() },
        Page::Place { view, place: PagePlace { shown: true, ..place } },
        Page::Close { view },
    ];
    let mut recorder = trace::Recorder::new(FakeHost::new(Behavior::default()));
    for page in &pages {
        recorder.page(page.clone());
    }
    let (host, events) = recorder.into_parts();
    assert_eq!(host.pages(), pages);
    let read: Vec<Event> = events.iter().map(|event| text::event(&text::line(event), 1).unwrap()).collect();
    assert_eq!(read, events);
    let replayed = |shown: &[Page]| {
        let mut replayer = trace::Replayer::new(events.clone());
        for page in shown {
            replayer.page(page.clone());
        }
        replayer.finish().map_err(|divergence| divergence.index)
    };
    assert_eq!(replayed(&pages), Ok(()));
    let other = PageView(1);
    let changes = [
        (0, Page::Open { view: other, place }),
        (0, Page::Open { view, place: PagePlace { width: 460, ..place } }),
        (0, Page::Place { view, place }),
        (1, Page::Load { view, at: kome::Instant::from_nanos(6), html: b"<html></html>".to_vec() }),
        (1, Page::Load { view, at: kome::Instant::from_nanos(5), html: b"<html><html>".to_vec() }),
        (1, Page::Load { view, at: kome::Instant::from_nanos(5), html: b"<html></htmL>".to_vec() }),
        (2, Page::Place { view, place }),
        (3, Page::Close { view: other }),
    ];
    for (at, change) in changes {
        let mut shown = pages.clone();
        shown[at] = change;
        assert_eq!(replayed(&shown), Err(at), "{:?}", shown[at]);
    }
}

#[test]
fn another_image_or_setting_or_runtime_is_refused() {
    let (_, trace) = record(HEADLESS, Behavior::default(), Options::default());
    assert_eq!(sake_windows::trace::replay(&trace, &mut Reference, EXIT_DURING_READ, Options::default()), Err(ReplayError::Image));
    let measured = sake::run::Program::exe(HEADLESS).listing(sake::run::FontList::Measured);
    assert_eq!(sake_windows::trace::replay(&trace, &mut Reference, measured, Options::default()), Err(ReplayError::Image));
    assert_eq!(sake_windows::trace::replay(&trace, &mut Reference, HEADLESS, options(7)), Err(ReplayError::Options));
    let steps = Options { step_limit: 99, ..Options::default() };
    assert_eq!(sake_windows::trace::replay(&trace, &mut Reference, HEADLESS, steps), Err(ReplayError::Options));
    let mut other = trace.clone();
    other.header.runtime = "sake 0.0.0 build 0".to_owned();
    assert!(matches!(sake_windows::trace::replay(&other, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::Runtime(_))));
    let mut ended = trace.clone();
    ended.end = format!("{:?}", End::Hung);
    assert!(matches!(sake_windows::trace::replay(&ended, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::End { .. })));
    let mut counted = trace;
    counted.steps = counted.steps.saturating_add(1);
    assert!(matches!(sake_windows::trace::replay(&counted, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::Steps { .. })));
}

#[test]
fn the_text_format_is_refused_line_by_line() {
    let (_, trace) = record(HEADLESS, Behavior::default(), Options::default());
    let written = text::write(&trace);
    assert!(matches!(text::parse(&written.replacen(trace::FORMAT, "sake-trace 0", 1)), Err(ReplayError::Version(_))));
    assert!(matches!(text::parse(&written.replacen("\nimage ", "\nimage 00", 1)), Err(ReplayError::Format { line: 3, .. })));
    assert!(matches!(text::parse(&format!("{written}extra\n")), Err(ReplayError::Format { .. })));
    assert!(matches!(text::event("poll 5 1.1.1 0 done 3 abc", 9), Err(ReplayError::Format { line: 9, .. })));
    for refused in ["ran 1", "ran 1 2 3", "open . r-- never err nope", "change . mkdir maybe", "change . move ok"] {
        assert!(matches!(text::event(refused, 1), Err(ReplayError::Format { .. })), "{refused}");
    }
    assert!(matches!(text::event("change 61 rmdir err not-empty", 1), Ok(Event::Change { result: Err(StorageError::NotEmpty), .. })));
    assert!(matches!(text::event("list 61 ok 2 62 file 3 63 dir", 1), Ok(Event::List { result: Ok(listed), .. }) if listed.len() == 2));
    for refused in ["list 61 ok 1 62 link", "list 61 ok 2 62 dir"] {
        assert!(matches!(text::event(refused, 1), Err(ReplayError::Format { .. })), "{refused}");
    }
    assert!(matches!(text::event("relocate 61 62 move replace ok 4", 1), Ok(Event::Relocate { result: Ok(4), .. })));
    assert!(matches!(text::event("relocate 61 62 copy keep err not-found", 1), Ok(Event::Relocate { result: Err(StorageError::NotFound), .. })));
    for refused in ["relocate 61 62 rename keep ok 1", "relocate 61 62 move maybe ok 1", "relocate 61 62 copy keep fine", "relocate 61 62 copy keep ok"] {
        assert!(matches!(text::event(refused, 1), Err(ReplayError::Format { .. })), "{refused}");
    }
    for refused in ["page paint 1", "page open 1 0 0 4 4 seen", "page open 1 0 0 -4 4 shown", "page place 1 0 0 4 4", "page load 1 0 3 abc", "page close 1 2"] {
        assert!(matches!(text::event(refused, 1), Err(ReplayError::Format { .. })), "{refused}");
    }
    assert!(matches!(text::event("list . err not-found", 1), Ok(Event::List { result: Err(StorageError::NotFound), .. })));
}

/// 音の鍵の中身を一つ変える。
fn alter(sound: &mut SoundKey) {
    match sound {
        SoundKey::Play { pcm, .. } => pcm[0] ^= 1,
        SoundKey::Music { file, .. } => file[0] ^= 1,
        SoundKey::Open { format, .. } => format.rate ^= 1,
        SoundKey::Close { stream } | SoundKey::Speed { stream, .. } => stream.0 ^= 1,
        SoundKey::Volume { left, .. } => *left ^= 1,
        other @ (SoundKey::Midi { .. } | SoundKey::Gain { .. } | SoundKey::Loudness { .. }) => panic!("出力でない {other:?}"),
    }
}

/// 鳴らした音の時刻 (時刻を持たない音の出来事なら `None`)。
fn played_at(sound: &mut SoundKey) -> Option<&mut kome::Instant> {
    match sound {
        SoundKey::Play { at, .. } | SoundKey::Music { at, .. } => Some(at),
        SoundKey::Open { .. } | SoundKey::Speed { .. } | SoundKey::Close { .. } | SoundKey::Volume { .. } => None,
        other @ (SoundKey::Midi { .. } | SoundKey::Gain { .. } | SoundKey::Loudness { .. }) => panic!("出力でない {other:?}"),
    }
}

/// `at` の 1 ナノ秒後。
fn later(at: kome::Instant) -> kome::Instant {
    kome::Instant::from_nanos(at.nanos().wrapping_add(1))
}
