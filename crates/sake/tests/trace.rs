//! 記録と再生: 偽のホストの様々な振る舞いで記録した実行が、テキストを通しても同じに再生
//! されること、記録の改変・実行ファイルの違い・設定の違いを再生が見つけること、縮めた記録が
//! 同じ終わり方で再生されることを確かめる。実ホストの記録は sake-cli の試験がコマンドとして確かめる。

use sake::text::Wtf8;
use kome::{Budget, Duration, Limits};
use proptest::prelude::*;
use sake::end::End;
use sake_host_fake::{Behavior, CancelPolicy, FakeHost, Timing};
use sake::host::{Browser, Page, PagePlace, PageView, SoundFormat, SoundSample, SoundSpeed, SoundStream, StorageError};
use sake::run::{Options, Outcome, Reference};
use sake_trace::{Event, Keep, ReplayError, SoundKey, Trace, text};
use sake_trace as trace;
use sake_testkit::{AUDIO, CLOCK, CLOCK_GOLDEN, EXIT_DURING_READ, FINDFILE, FINDFILE_EXIT, FOLDERS, FOLDERS_EXIT, GUI, HARDLINK, HARDLINK_EXIT, MOVECOPY, MOVECOPY_EXIT, HEADLESS, HEADLESS_DATA, HEADLESS_GOLDEN};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits as CacheLimits, Translator};
use sake_wasmi::{Block, Wasmi};

fn host(behavior: Behavior) -> FakeHost {
    let mut host = FakeHost::new(behavior);
    host.add_file("data.txt", HEADLESS_DATA);
    host
}

fn record(exe: &[u8], behavior: Behavior, options: Options) -> (Outcome, Trace) {
    let (outcome, trace, _) = sake_windows::trace::record(host(behavior), &mut Reference, exe, options);
    (outcome, trace)
}

/// テキストに書いて読み戻し、再生する。
fn round_trip(exe: &[u8], trace: &Trace, options: Options) -> Result<Outcome, ReplayError> {
    let written = text::write(trace);
    let parsed = text::parse(&written)?;
    assert_eq!(&parsed, trace, "テキストを通すと記録が変わった");
    assert_eq!(text::write(&parsed), written);
    sake_windows::trace::replay(&parsed, &mut Reference, exe, options)
}

fn behaviors() -> impl Strategy<Value = Behavior> {
    let fail = proptest::option::of(proptest::sample::select(StorageError::ALL.to_vec()));
    // ホストが止める命令の数 (0 は最初から止める)。
    let halt = proptest::option::weighted(0.2, prop_oneof![Just(0u64), 1u64..200_000]);
    (0u64..20_000_000, any::<bool>(), proptest::option::of(1u32..32), any::<bool>(), 0u64..2_000, any::<bool>(), fail, halt).prop_map(
        |(latency, unannounced, chunk, duplicate, step_cost, ignore, fail, halt_after)| Behavior {
            latency: Duration::from_nanos(latency),
            timing: if unannounced { Timing::Unannounced } else { Timing::Announced },
            chunk,
            fail,
            cancel: if ignore { CancelPolicy::Ignore } else { CancelPolicy::Honor },
            duplicate,
            step_cost: Duration::from_nanos(step_cost),
            halt_after,
            wall: Behavior::WALL,
        },
    )
}

fn options(quantum: u64) -> Options {
    Options { limits: Limits::DEFAULT.with_quantum(Budget::new(quantum)), ..Options::default() }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// どの振る舞い (失敗を含む) で記録しても、テキストを通した再生が同じ結果になる。
    #[test]
    fn any_recorded_run_replays_the_same(behavior in behaviors(), quantum in 1u64..5_000, exit_early in any::<bool>()) {
        let exe = if exit_early { EXIT_DURING_READ } else { HEADLESS };
        let (outcome, trace) = record(exe, behavior, options(quantum));
        prop_assert_eq!(round_trip(exe, &trace, options(quantum)), Ok(outcome));
    }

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

    /// どんなテキストでも、読めないなら誤りを返す (止まらない)。読めたものは書き直しても同じものに読める。
    #[test]
    fn any_text_is_read_or_refused(lines in proptest::collection::vec("[ -~]{0,40}", 0..8), keep in 0usize..12) {
        let (_, trace) = record(HEADLESS, Behavior::default(), Options::default());
        let written = text::write(&trace);
        let mut mixed: Vec<String> = written.lines().take(keep).map(str::to_owned).collect();
        mixed.extend(lines);
        if let Ok(read) = text::parse(&mixed.join("\n")) {
            prop_assert_eq!(text::parse(&text::write(&read)), Ok(read));
        }
        for line in &mixed {
            if let Ok(event) = text::event(line, 1) {
                prop_assert_eq!(text::event(&text::line(&event), 1), Ok(event));
            }
        }
    }
}

proptest! {
    /// 音の形式と速さの行は、どの値でも書いた通りに読め、無い表し方と有限の正の数でない速さは誤りになる。
    #[test]
    fn sound_formats_and_speeds_are_read_back(stream in any::<u32>(), rate in any::<u32>(), channels in any::<u16>(), bits in any::<u32>()) {
        for sample in [SoundSample::Unsigned8, SoundSample::Signed16, SoundSample::Float32] {
            let opened = Event::Sound(SoundKey::Open { stream: SoundStream(stream), format: SoundFormat { rate, channels, sample } });
            prop_assert_eq!(text::event(&text::line(&opened), 1), Ok(opened));
        }
        let unknown = format!("sound open {stream} {rate} {channels} 24");
        prop_assert!(text::event(&unknown, 1).is_err());
        let line = format!("sound speed {stream} {bits}");
        match SoundSpeed::new(f32::from_bits(bits)) {
            Some(speed) => {
                prop_assert_eq!(speed.ratio().to_bits(), bits);
                prop_assert_eq!(text::event(&line, 1), Ok(Event::Sound(SoundKey::Speed { stream: SoundStream(stream), speed })));
                prop_assert_eq!(text::line(&Event::Sound(SoundKey::Speed { stream: SoundStream(stream), speed })), line);
            }
            None => prop_assert!(text::event(&line, 1).is_err()),
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 6, ..ProptestConfig::default() })]

    /// 縮めた記録は元より短く、同じ終わり方で再生される。もう一度縮めても変わらない。
    #[test]
    fn a_minimized_run_keeps_its_end(behavior in behaviors()) {
        let behavior = Behavior { chunk: Some(behavior.chunk.unwrap_or(4)), duplicate: true, halt_after: None, ..behavior };
        let (outcome, trace) = record(HEADLESS, behavior, Options::default());
        let minimized = sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &Keep::End).unwrap();
        prop_assert!(minimized.events.len() < trace.events.len(), "{} -> {}", trace.events.len(), minimized.events.len());
        let replayed = round_trip(HEADLESS, &minimized, Options::default()).unwrap();
        prop_assert_eq!(replayed.end, outcome.end);
        prop_assert_eq!(sake_windows::trace::minimize(&minimized, &mut Reference, HEADLESS, Options::default(), &Keep::End).unwrap(), minimized);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

    /// 出力の一部を保つように縮めた記録は、短く、その一部を出力し、記録として再生できる。
    /// 元の出力に無い並びを保たせようとすると断る。
    #[test]
    fn a_minimized_run_keeps_the_chosen_output(chunk in 1u32..6, start in 0usize..400, len in 1usize..24) {
        let golden = HEADLESS_GOLDEN;
        let start = start.min(golden.len().saturating_sub(1));
        let wanted = golden.get(start..start.saturating_add(len).min(golden.len())).unwrap().to_vec();
        let behavior = Behavior { chunk: Some(chunk), duplicate: true, ..Behavior::default() };
        let (_, trace) = record(HEADLESS, behavior, Options::default());
        let keep = Keep::Output(wanted.clone());
        let minimized = sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &keep).unwrap();
        prop_assert!(minimized.events.len() < trace.events.len());
        let replayed = round_trip(HEADLESS, &minimized, Options::default());
        prop_assert!(replayed.is_ok(), "{replayed:?}");
        let mut output = Vec::new();
        for event in &minimized.events {
            if let Event::Write { bytes, .. } = event {
                output.extend_from_slice(bytes);
            }
        }
        prop_assert!(output.windows(wanted.len()).any(|window| window == wanted.as_slice()));
        let mut absent = wanted;
        absent.push(0);
        prop_assert_eq!(sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &Keep::Output(absent)), Err(ReplayError::NotKept));
    }
}

/// ホストが止めた実行 (最初から止めた実行を含む) の記録は、同じ所で止まって再生される。
#[test]
fn a_halting_host_is_recorded_and_replayed() {
    for after in [0u64, 1, 500, 5_000] {
        let behavior = Behavior { halt_after: Some(after), ..Behavior::default() };
        let (outcome, trace) = record(HEADLESS, behavior, Options::default());
        assert_eq!(outcome.end, End::Halted, "{after} 命令で止めた");
        assert!(trace.events.contains(&Event::Halted), "{after}: 止めた答えが記録に無い");
        assert_eq!(round_trip(HEADLESS, &trace, Options::default()), Ok(outcome), "{after}");
        let small = sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &Keep::End).unwrap();
        assert_eq!(sake_windows::trace::replay(&small, &mut Reference, HEADLESS, Options::default()).map(|replayed| replayed.end), Ok(End::Halted), "{after}");
    }
}

/// 壁時計を読む実行の記録は、記録した壁時計の応答で同じ出力に再生され、縮めた記録 (台本のホスト)
/// も壁時計の応答を記録の順に返す。どの壁時計とずれで記録しても同じ。
#[test]
fn a_run_that_reads_the_wall_clock_is_recorded_and_replayed() {
    for (seconds, bias) in [(0u64, 0i32), (1_000_000_000, -540), (2_000_000_000, 300)] {
        let wall = sake::host::WallClock { utc: sake::host::WallClock::EPOCH_1970.saturating_add(seconds.saturating_mul(10_000_000)), bias };
        let (outcome, trace) = record(CLOCK, Behavior { wall, ..Behavior::default() }, Options::default());
        assert!(trace.events.iter().any(|event| matches!(event, Event::Wall { at } if at.bias == bias)), "{seconds}: 壁時計が記録に無い");
        let output: Vec<u8> = trace.events.iter().filter_map(|event| if let Event::Write { bytes, .. } = event { Some(bytes.clone()) } else { None }).flatten().collect();
        assert_eq!(String::from_utf8_lossy(&output), String::from_utf8_lossy(CLOCK_GOLDEN), "{seconds}");
        let end = outcome.end.clone();
        assert_eq!(round_trip(CLOCK, &trace, Options::default()), Ok(outcome), "{seconds}");
        let small = sake_windows::trace::minimize(&trace, &mut Reference, CLOCK, Options::default(), &Keep::End).unwrap();
        assert_eq!(sake_windows::trace::replay(&small, &mut Reference, CLOCK, Options::default()).map(|replayed| replayed.end), Ok(end), "{seconds}");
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

/// 参照実行器の記録は、翻訳した実行 (baseline と最適化) で別の実行器として再生でき、同じ結果になる。同じ実行器では
/// 別の実行器としての再生を拒み、記録の答えを一つ変えると別の実行器の再生も食い違う。
#[test]
fn a_record_replays_on_the_other_executors() {
    let translator = |profile| sake_jit::Jit(Translator::<Wasmi, Block>::new(Wasmi::new().unwrap(), profile, CacheLimits::DEFAULT));
    for exe in [GUI, AUDIO, HEADLESS] {
        let (outcome, trace, _) = sake_windows::trace::record(host(Behavior::default()), &mut Reference, exe, Options::default());
        for profile in [TargetProfile::BASELINE, TargetProfile::OPTIMIZING] {
            assert_eq!(sake_windows::trace::cross_replay(&trace, &mut translator(profile), exe, Options::default()), Ok(outcome.clone()), "{profile:?}");
        }
        assert!(matches!(sake_windows::trace::cross_replay(&trace, &mut Reference, exe, Options::default()), Err(ReplayError::Executor(_))));
        let other = Options { step_limit: Options::default().step_limit.saturating_add(1), ..Options::default() };
        assert!(matches!(sake_windows::trace::cross_replay(&trace, &mut translator(TargetProfile::OPTIMIZING), exe, other), Err(ReplayError::Options)));
        let steps = Trace { steps: trace.steps.saturating_add(1), ..trace };
        assert!(matches!(sake_windows::trace::cross_replay(&steps, &mut translator(TargetProfile::OPTIMIZING), exe, Options::default()), Err(ReplayError::Steps { .. })));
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
                Some(Event::Sound(SoundKey::Play { pcm, .. })) => pcm[0] ^= 1,
                Some(Event::Sound(SoundKey::Music { file, .. })) => file[0] ^= 1,
                Some(Event::Sound(SoundKey::Open { format, .. })) => format.rate ^= 1,
                Some(Event::Sound(SoundKey::Close { stream } | SoundKey::Speed { stream, .. })) => stream.0 ^= 1,
                Some(Event::Sound(SoundKey::Volume { left, .. })) => *left ^= 1,
                other => panic!("出力でない {other:?}"),
            }
            match sake_windows::trace::replay(&changed, &mut Reference, exe, Options::default()) {
                Err(ReplayError::Diverged(divergence)) => assert_eq!(divergence.index, at, "{divergence:?}"),
                other => panic!("{at} の変更を見つけなかった: {other:?}"),
            }
            let mut moved = trace.clone();
            match moved.events.get_mut(at) {
                Some(Event::Frame(frame)) => frame.at = kome::Instant::from_nanos(frame.at.nanos().wrapping_add(1)),
                Some(Event::Sound(SoundKey::Play { at: played, .. } | SoundKey::Music { at: played, .. })) => *played = kome::Instant::from_nanos(played.nanos().wrapping_add(1)),
                Some(Event::Sound(SoundKey::Open { .. } | SoundKey::Speed { .. } | SoundKey::Close { .. } | SoundKey::Volume { .. })) => continue,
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
fn a_cancelled_read_is_recorded_and_replayed() {
    for cancel in [CancelPolicy::Honor, CancelPolicy::Ignore] {
        let behavior = Behavior { latency: Duration::from_nanos(1_000_000_000), cancel, ..Behavior::default() };
        let (outcome, trace) = record(EXIT_DURING_READ, behavior, Options::default());
        assert_eq!(outcome.end, End::Exited { code: 3, exception: None });
        assert!(trace.events.iter().any(|event| matches!(event, Event::Cancel { .. })));
        assert_eq!(round_trip(EXIT_DURING_READ, &trace, Options::default()), Ok(outcome));
    }
}

/// ディレクトリを作る・消す、ファイルを消すやり取り (失敗の答えを含む) を記録し、テキストを通して再生する。
/// 変更の一つを別の変更に書き換えた記録は、その位置で食い違う。
#[test]
fn a_directory_change_is_recorded_and_replayed() {
    let (outcome, trace) = record(FOLDERS, Behavior::default(), Options::default());
    assert_eq!(outcome.end, End::Exited { code: FOLDERS_EXIT, exception: None });
    let changes = trace.events.iter().filter(|event| matches!(event, Event::Change { .. })).count();
    assert!(changes > 20, "{changes}");
    assert!(trace.events.iter().any(|event| matches!(event, Event::Change { result: Err(StorageError::NotEmpty), .. })));
    assert_eq!(round_trip(FOLDERS, &trace, Options::default()), Ok(outcome.clone()));
    let minimized = sake_windows::trace::minimize(&trace, &mut Reference, FOLDERS, Options::default(), &Keep::End).unwrap();
    assert_eq!(round_trip(FOLDERS, &minimized, Options::default()).map(|replayed| replayed.end), Ok(outcome.end));
    let mut changed = trace;
    let at = changed.events.iter().position(|event| matches!(event, Event::Change { .. })).unwrap();
    if let Some(Event::Change { change, .. }) = changed.events.get_mut(at) {
        *change = sake::host::Change::RemoveFile;
    }
    assert!(matches!(sake_windows::trace::replay(&changed, &mut Reference, FOLDERS, Options::default()), Err(ReplayError::Diverged(_))));
}

/// 名前を移す・写すやり取り (失敗の答えを含む) を記録し、テキストを通して再生する。移し方を書き換えた記録は、
/// その位置で食い違う。
#[test]
fn a_relocation_is_recorded_and_replayed() {
    let (outcome, trace) = record(MOVECOPY, Behavior::default(), Options::default());
    assert_eq!(outcome.end, End::Exited { code: MOVECOPY_EXIT, exception: None });
    assert!(trace.events.iter().any(|event| matches!(event, Event::Relocate { result: Ok(_), .. })));
    assert!(trace.events.iter().any(|event| matches!(event, Event::Relocate { result: Err(StorageError::AlreadyExists), .. })));
    assert_eq!(round_trip(MOVECOPY, &trace, Options::default()), Ok(outcome));
    let mut changed = trace;
    let at = changed.events.iter().position(|event| matches!(event, Event::Relocate { .. })).unwrap();
    if let Some(Event::Relocate { how, .. }) = changed.events.get_mut(at) {
        how.replace = !how.replace;
    }
    assert!(matches!(sake_windows::trace::replay(&changed, &mut Reference, MOVECOPY, Options::default()), Err(ReplayError::Diverged(_))));
}

/// リンクを足すやり取りとファイルの見分けを記録し、テキストを通して再生する。足す名前を書き換えた記録は、その位置で食い違う。
#[test]
fn a_link_is_recorded_and_replayed() {
    let (outcome, trace) = record(HARDLINK, Behavior::default(), Options::default());
    assert_eq!(outcome.end, End::Exited { code: HARDLINK_EXIT, exception: None });
    assert!(trace.events.iter().any(|event| matches!(event, Event::Link { result: Ok(()), .. })));
    assert!(trace.events.iter().any(|event| matches!(event, Event::Link { result: Err(StorageError::AlreadyExists), .. })));
    assert!(trace.events.iter().any(|event| matches!(event, Event::Identify { result: Ok(Some(found)), .. } if found.links > 1)));
    assert_eq!(round_trip(HARDLINK, &trace, Options::default()), Ok(outcome));
    let mut changed = trace;
    let at = changed.events.iter().position(|event| matches!(event, Event::Link { .. })).unwrap();
    if let Some(Event::Link { name, .. }) = changed.events.get_mut(at) {
        *name = sake::host::HostPath::new(vec![Wtf8::from("elsewhere")]);
    }
    assert!(matches!(sake_windows::trace::replay(&changed, &mut Reference, HARDLINK, Options::default()), Err(ReplayError::Diverged(_))));
}

/// ディレクトリの中を並べるやり取り (失敗の答えを含む) を記録し、テキストを通して再生する。並べた答えの名前を
/// 書き換えた記録は、ゲストの出力が変わる。
#[test]
fn a_listing_is_recorded_and_replayed() {
    let (outcome, trace) = record(FINDFILE, Behavior::default(), Options::default());
    assert_eq!(outcome.end, End::Exited { code: FINDFILE_EXIT, exception: None });
    assert!(trace.events.iter().any(|event| matches!(event, Event::List { result: Ok(listed), .. } if listed.len() > 4)));
    assert!(trace.events.iter().any(|event| matches!(event, Event::List { result: Err(StorageError::NotFound | StorageError::PathNotFound), .. })));
    assert_eq!(round_trip(FINDFILE, &trace, Options::default()), Ok(outcome));
    let mut changed = trace;
    let at = changed.events.iter().position(|event| matches!(event, Event::List { .. })).unwrap();
    if let Some(Event::List { path, .. }) = changed.events.get_mut(at) {
        *path = sake::host::HostPath::new(vec![Wtf8::from("elsewhere")]);
    }
    assert!(matches!(sake_windows::trace::replay(&changed, &mut Reference, FINDFILE, Options::default()), Err(ReplayError::Diverged(_))));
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

#[test]
fn minimizing_merges_short_transfers() {
    let submits = |trace: &Trace| trace.events.iter().filter(|event| matches!(event, Event::Submit { .. })).count();
    let (outcome, trace) = record(HEADLESS, Behavior { chunk: Some(1), latency: Duration::from_nanos(2_000_000), ..Behavior::default() }, Options::default());
    let minimized = sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &Keep::End).unwrap();
    assert!(submits(&minimized) < submits(&trace), "{} -> {}", submits(&trace), submits(&minimized));
    assert!(!minimized.events.iter().any(|event| matches!(event, Event::Poll { finished: Some(polled), .. } if polled.ticket.part > 1)));
    assert_eq!(sake_windows::trace::replay(&minimized, &mut Reference, HEADLESS, Options::default()).unwrap().end, outcome.end);
}

/// 縮めた記録は台本のホストで転送を受けた時刻に終端させるので、読み終えた後の時刻を終わり方に使う実行は、
/// どの形でも終わり方を保たない。そのときは元の記録を返す (保たない短い記録を返さない)。
#[test]
fn a_shape_that_changes_the_end_is_not_taken() {
    use sake_testkit::synth::{Arg, Call, Name, program};
    let open = Call::kernel32("CreateFileA", &[Arg::Name(Name::Data), Arg::Value(0x8000_0000), Arg::Value(1), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]);
    let read = Call::kernel32("ReadFile", &[Arg::Result(0), Arg::Data(0), Arg::Value(64), Arg::Data(128), Arg::Value(0)]);
    let exe = program(&[open, read, Call::kernel32("GetTickCount", &[])], &[]);
    let behavior = Behavior { chunk: Some(4), latency: Duration::from_nanos(40_000_000), ..Behavior::default() };
    let (outcome, trace) = record(&exe, behavior, Options::default());
    assert!(matches!(outcome.end, End::Exited { code, .. } if code >= 40), "読み終えた後の時刻 {:?}", outcome.end);
    assert_eq!(sake_windows::trace::minimize(&trace, &mut Reference, exe.as_slice(), Options::default(), &Keep::End).unwrap(), trace);
}

/// ワークスペースの根からの相対パスで、`dir` 以下の全てのファイル。
fn sources(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else { continue };
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                out.push(path.strip_prefix(root)?.to_str().ok_or("UTF-8 でないパス")?.replace('\\', "/"));
            }
        }
    }
    Ok(())
}

/// ビルドの識別は、実行結果に効く全てのファイル (各 crate の src・build script・Cargo.toml、
/// guest/ の C のランタイムのソースと表の元の測った出力、固定した依存) を含み、その内容のハッシュである。
/// 含めるべきファイルは、build.rs の選び方を写さずに、ディレクトリを見て数える (レビュー c874c9f §1.4)。
#[test]
fn the_build_identity_names_the_sources_it_was_built_from() {
    use sha2::{Digest, Sha256};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let listed: sake_ordered::BTreeSet<&str> = sake_windows::trace::BUILD_FILES.lines().collect();
    let mut wanted = vec!["Cargo.toml".to_owned(), "Cargo.lock".to_owned(), "guest/cp932.golden".to_owned()];
    sources(&root, &root.join("guest/crt"), &mut wanted).unwrap();
    for entry in std::fs::read_dir(root.join("crates")).unwrap() {
        let dir = entry.unwrap().path();
        for file in ["Cargo.toml", "build.rs"] {
            if dir.join(file).is_file() {
                wanted.push(dir.join(file).strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/"));
            }
        }
        sources(&root, &dir.join("src"), &mut wanted).unwrap();
        sources(&root, &dir.join("build"), &mut wanted).unwrap();
    }
    // guest/crt の C が import する関数の表も、DLL の中身を決める。
    for def in ["guest/kernel32.def", "guest/sake.def", "guest/sakequartz.def", "guest/sakeuser32.def"] {
        wanted.push(def.to_owned());
    }
    let missing: Vec<_> = wanted.iter().filter(|file| !listed.contains(file.as_str())).collect();
    assert!(missing.is_empty(), "ビルドの識別に入っていない: {missing:?}");
    assert!(listed.iter().any(|file| file.ends_with("/build.rs")) && listed.contains("guest/crt/msvcrt.c"));
    // 識別は、一覧のファイルの内容のハッシュ。
    let mut hash = Sha256::new();
    for file in &listed {
        let bytes = std::fs::read(root.join(file)).unwrap();
        hash.update(file.as_bytes());
        hash.update([0]);
        hash.update(u64::try_from(bytes.len()).unwrap().to_le_bytes());
        hash.update(&bytes);
    }
    let expected: String = hash.finalize().iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text });
    assert_eq!(sake_windows::trace::BUILD, expected, "ビルドの識別がいまのソースのハッシュでない");
    assert!(sake_windows::trace::runtime().contains(&format!(" build {expected} ")));
    // 同じ版・同じ kome で、ビルドだけが違う記録も断る。
    let (_, recorded) = record(HEADLESS, Behavior::default(), Options::default());
    let mut other = recorded;
    other.header.runtime = sake_windows::trace::runtime().replace(sake_windows::trace::BUILD, &"0".repeat(64));
    assert!(matches!(sake_windows::trace::replay(&other, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::Runtime(_))));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// 組み込んだ C のランタイムの DLL のどのバイトが変わっても、ランタイムの識別が変わる (ソースのハッシュが同じでも、組み込みの DLL だけが違うランタイムを見分ける。レビュー c874c9f §1.4)。
    #[test]
    fn the_runtime_identity_changes_with_any_byte_of_the_embedded_crt(which in any::<prop::sample::Index>(), at in any::<prop::sample::Index>(), flip in 1u8..=255) {
        let ours = trace::embedded(&sake_crt::EMBEDDED);
        let named = format!(" crt {ours}");
        prop_assert!(sake_windows::trace::runtime().ends_with(&named));
        let slot = which.index(sake_crt::EMBEDDED.len());
        let (name, bytes) = sake_crt::EMBEDDED[slot];
        let mut changed = bytes.to_vec();
        let position = at.index(changed.len());
        changed[position] ^= flip;
        let mut others = sake_crt::EMBEDDED.to_vec();
        others[slot] = (name, &changed);
        prop_assert_ne!(&trace::embedded(&others), &ours);
        // 名前だけが違っても違う。
        others[slot] = ("msvcr71.dll", bytes);
        prop_assert_ne!(trace::embedded(&others), ours);
    }
}

/// 組み込んだ C のランタイムの DLL だけが違うランタイムの記録は、再生を断る。
#[test]
fn a_trace_of_another_embedded_crt_is_refused() {
    let ours = trace::embedded(&sake_crt::EMBEDDED);
    let mut changed = sake_crt::WEB_BROWSER.to_vec();
    changed[0] ^= 1;
    let mut others = sake_crt::EMBEDDED.to_vec();
    others[3].1 = &changed;
    let theirs = trace::embedded(&others);
    let (_, recorded) = record(HEADLESS, Behavior::default(), Options::default());
    let mut other = recorded;
    other.header.runtime = sake_windows::trace::runtime().replace(&ours, &theirs);
    assert_ne!(other.header.runtime, sake_windows::trace::runtime());
    assert!(matches!(sake_windows::trace::replay(&other, &mut Reference, HEADLESS, Options::default()), Err(ReplayError::Runtime(_))));
}
