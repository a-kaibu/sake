//! 記録した実行は、同じに再生される。

use sake::text::Wtf8;
use kome::Duration;
use proptest::prelude::*;
use sake::end::End;
use sake_host_fake::{Behavior, CancelPolicy};
use sake::host::{SoundFormat, SoundSample, SoundSpeed, SoundStream, StorageError};
use sake::run::{Options, Reference};
use sake_trace::{Event, Keep, ReplayError, SoundKey, Trace, text};
use sake_testkit::{AUDIO, CLOCK, CLOCK_GOLDEN, EXIT_DURING_READ, FINDFILE, FINDFILE_EXIT, FOLDERS, FOLDERS_EXIT, GUI, HARDLINK, HARDLINK_EXIT, MOVECOPY, MOVECOPY_EXIT, HEADLESS};
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits as CacheLimits, Translator};
use sake_wasmi::{Block, Wasmi};
use crate::tools::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// どの振る舞い (失敗を含む) で記録しても、テキストを通した再生が同じ結果になる。
    #[test]
    fn any_recorded_run_replays_the_same(behavior in behaviors(), quantum in 1u64..5_000, exit_early in any::<bool>()) {
        let exe = if exit_early { EXIT_DURING_READ } else { HEADLESS };
        let (outcome, trace) = record(exe, behavior, options(quantum));
        prop_assert_eq!(round_trip(exe, &trace, options(quantum)), Ok(outcome));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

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
            let opened = Event::Sound(Box::new(SoundKey::Open { stream: SoundStream(stream), format: SoundFormat { rate, channels, sample } }));
            prop_assert_eq!(text::event(&text::line(&opened), 1), Ok(opened));
        }
        let unknown = format!("sound open {stream} {rate} {channels} 24");
        prop_assert!(text::event(&unknown, 1).is_err());
        let line = format!("sound speed {stream} {bits}");
        match SoundSpeed::new(f32::from_bits(bits)) {
            Some(speed) => {
                prop_assert_eq!(speed.ratio().to_bits(), bits);
                prop_assert_eq!(text::event(&line, 1), Ok(Event::Sound(Box::new(SoundKey::Speed { stream: SoundStream(stream), speed }))));
                prop_assert_eq!(text::line(&Event::Sound(Box::new(SoundKey::Speed { stream: SoundStream(stream), speed }))), line);
            }
            None => prop_assert!(text::event(&line, 1).is_err()),
        }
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
        **name = sake::host::HostPath::new(vec![Wtf8::from("elsewhere")]);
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
        **path = sake::host::HostPath::new(vec![Wtf8::from("elsewhere")]);
    }
    assert!(matches!(sake_windows::trace::replay(&changed, &mut Reference, FINDFILE, Options::default()), Err(ReplayError::Diverged(_))));
}
