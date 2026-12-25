//! プロファイラーの計測点: 計測した実行は計測しない実行と同じ結果になり (終わり方・命令の数・
//! 仮想時刻・ホストから見えた全て)、記録はゲストの命令を全て一度ずつ数え、枠が入れ子として閉じ、
//! 段・Win32 API・kome の操作・ゲストの関数に名前を付ける。標本の間隔 (実行権の予算を分ける細かさ)
//! を変えても結果は変わらない (性質の試験)。

#[cfg(test)]
#[path = "common/dlls.rs"]
mod dlls;

#[cfg(test)]
mod profile {
    use core::num::NonZeroU64;
    use std::collections::BTreeSet;

    use proptest::prelude::*;
    use sake::end::{End, Unsupported};
    use sake_host_fake::{Behavior, FakeHost, Seen};
    use sake::run::{Executor, Library, Metered, Options, Outcome, Program, Reference};
    use sake_windows::run_program;
    use sake_meter::Meter;
    use sake_meter::capture::Capture;
    use sake_meter::event::{Gauge, Mark, Missing, Returned};
    use sake_meter::experience::Experience;
    use sake_meter::profile::Profile;
    use sake_meter::recorder::{Clock, NoAllocs, Recorder};
    use sake_testkit::{AUDIO, DDRAW, DLL, DLLMOD, DLL_EXIT, HEADLESS, GDI, HEADLESS_DATA, WINDOW};
    use sake_wasm::TargetProfile;
    use sake_wasm::dispatch::{Limits, Translator};
    use sake_wasmi::Wasmi;

    /// 読むたびに 1 進む時計 (記録を決定的にする)。
    struct Ticks(u64);

    impl Clock for Ticks {
        fn now_ns(&mut self) -> u64 {
            self.0 = self.0.saturating_add(1);
            self.0
        }
    }

    fn execute<X: Executor>(program: Program<'_>, executor: &mut X) -> (Outcome, Seen) {
        let mut host = FakeHost::new(Behavior::default());
        host.add_file("data.txt", HEADLESS_DATA);
        let outcome = run_program(&mut host, executor, program, Options::default());
        (outcome, host.seen())
    }

    fn jit() -> sake_jit::Jit<Wasmi> {
        sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, Limits::DEFAULT))
    }

    /// 計測した実行が計測しない実行と同じで、記録が全ての命令を数え、枠が閉じていることを確かめ、記録を返す。
    fn profiled<X: Executor>(program: Program<'_>, plain: X, metered: X, sampling: Option<NonZeroU64>) -> Profile {
        let mut plain = plain;
        let expected = execute(program, &mut plain);
        let mut metered = Metered { inner: metered, meter: Recorder::new(Ticks(0), NoAllocs, sampling) };
        assert_eq!(metered.meter.sampling(), sampling);
        let got = execute(program, &mut metered);
        assert_eq!(got, expected, "計測した実行が計測しない実行と違う");
        assert_eq!(metered.meter.depth(), 0, "閉じていない枠がある");
        let profile = metered.meter.finish();
        assert_eq!(profile.meta.unbalanced, 0, "閉じ忘れた枠がある");
        assert_eq!(profile.total_steps(), expected.0.steps, "記録の命令の数が実行の命令の数と違う");
        // 書いて読んでも同じ記録。
        assert_eq!(Profile::read(&profile.write()).unwrap(), profile);
        profile
    }

    fn names(profile: &Profile) -> BTreeSet<String> {
        profile.rows.iter().flat_map(|row| row.stack.iter().cloned()).collect()
    }

    /// 枠の名前で終わる行の入った回数の和。
    fn entered(profile: &Profile, name: &str) -> u64 {
        profile.rows.iter().filter(|row| row.stack.last().map(String::as_str) == Some(name)).map(|row| row.calls).sum()
    }

    /// 標本は実行の区切り (API の出入り) ごとではなく、同じスレッドが間隔の命令を実行するたびに取る。
    /// 間隔が実行の全体より長ければ、標本はスレッドが変わるときだけで、実行の区切りよりずっと少ない。
    #[test]
    fn sampling_keeps_its_interval_across_short_runs() {
        let long = profiled(Program::exe(WINDOW), Reference, Reference, NonZeroU64::new(u64::MAX));
        let runs = entered(&long, "[段] 実行");
        let samples = entered(&long, "[段] 標本");
        assert!(runs > 20, "区切りの多い実行で試す: {runs}");
        assert!(samples >= 1 && samples * 10 < runs, "間隔より短い実行の区切りごとに標本を取った: 標本 {samples}、区切り {runs}");
        // 間隔ごとに取る: 標本の数は命令の数を間隔で割った数と区切り (スレッドの切り替え) の数で抑えられる。
        let interval = 5_000u64;
        let short = profiled(Program::exe(WINDOW), Reference, Reference, NonZeroU64::new(interval));
        let steps = short.total_steps();
        let samples = entered(&short, "[段] 標本");
        assert!(samples > steps / interval / 2, "間隔ごとに標本を取っていない: {samples} ({steps} 命令)");
    }

    #[test]
    fn a_profiled_run_matches_the_plain_run_and_names_its_frames() {
        let sampling = NonZeroU64::new(1000);
        let profile = profiled(Program::exe(HEADLESS), Reference, Reference, sampling);
        let seen = names(&profile);
        for name in ["[段] 起動", "[段] 実行", "[段] 標本", "[段] サービス", "[段] Effectの処理", "[段] 後始末", "[kome] grant", "[kome] relinquish", "[kome] advance", "[kome] poll_effect", "[入口] スレッドの復帰"] {
            assert!(seen.contains(name), "{name} が無い: {seen:?}");
        }
        assert!(seen.iter().any(|name| name.starts_with("[API] kernel32!")), "{seen:?}");
        // ゲストの関数は実行ファイルの中の位置で呼ぶ。
        assert!(seen.iter().any(|name| name.starts_with("[ゲスト] program+0x")), "{seen:?}");
        // API の枠はサービスの中にあり、ゲストの関数の枠は実行の中にある。
        for row in &profile.rows {
            if let Some(api) = row.stack.iter().position(|name| name.starts_with("[API] ")) {
                assert_eq!(row.stack.get(api.wrapping_sub(1)).map(String::as_str), Some("[段] サービス"), "{:?}", row.stack);
            }
            if let Some(guest) = row.stack.iter().position(|name| name.starts_with("[ゲスト] ")) {
                assert!(row.stack[..guest].iter().any(|name| name == "[段] 実行"), "{:?}", row.stack);
            }
        }
        // 標本を取らなければ、ゲストの関数の枠は無い。
        let unsampled = profiled(Program::exe(HEADLESS), Reference, Reference, None);
        assert!(!names(&unsampled).iter().any(|name| name.starts_with("[ゲスト]")));
        assert!(names(&unsampled).contains("[段] 実行"));
    }

    #[test]
    fn a_profiled_translated_run_names_the_translation_phases() {
        let profile = profiled(Program::exe(HEADLESS), jit(), jit(), NonZeroU64::new(5000));
        let seen = names(&profile);
        assert!(seen.iter().any(|name| name.starts_with("[参照実行] ")), "{seen:?}");
        for name in ["[段] 持ち上げ(SSA)", "[段] 簡約", "[段] 重複ロードの削減", "[段] 生成(最適化の段)", "[段] 読み込み(instantiate)", "[段] 初回呼び出し"] {
            assert!(seen.contains(name), "{name} が無い: {seen:?}");
        }
        // 翻訳の段は実行の中にある。
        for row in &profile.rows {
            if row.stack.last().is_some_and(|name| name == "[段] 持ち上げ(SSA)") {
                assert!(row.stack.iter().any(|name| name == "[段] 実行"), "{:?}", row.stack);
            }
        }
        // baseline の段だけの翻訳。置き場が小さければ空にする段も現れる。
        let small = Limits { blocks: 2, bytes: 1 << 16 };
        let baseline = sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), TargetProfile::BASELINE, small));
        let again = sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), TargetProfile::BASELINE, small));
        let seen = names(&profiled(Program::exe(HEADLESS), baseline, again, None));
        assert!(seen.contains("[段] 翻訳(baseline)") && seen.contains("[段] 置き場を空にする"), "{seen:?}");
    }

    #[test]
    fn dll_functions_are_named_by_their_exports() {
        let libraries = super::dlls::both();
        let program = Program::exe(DLL).with_libraries(&libraries);
        let profile = profiled(program, Reference, Reference, NonZeroU64::new(1));
        assert_eq!(execute(program, &mut Reference).0.end, End::Exited { code: DLL_EXIT, exception: None });
        let seen = names(&profile);
        assert!(seen.iter().any(|name| name.starts_with("[ゲスト] dllbase.dll!") || name.starts_with("[ゲスト] dllmod.dll!")), "{seen:?}");
    }

    /// 引数を記録する型 `capture` で計測して実行した記録。
    fn captured(program: Program<'_>, capture: Capture, host: &mut FakeHost) -> (Outcome, Profile) {
        let mut metered = Metered { inner: Reference, meter: Recorder::new(Ticks(0), NoAllocs, NonZeroU64::new(1000)).with_capture(capture) };
        let outcome = run_program(host, &mut metered, program, Options::default());
        (outcome, metered.meter.finish())
    }

    fn headless_host() -> FakeHost {
        let mut host = FakeHost::new(Behavior::default());
        host.add_file("data.txt", HEADLESS_DATA);
        host
    }

    #[test]
    fn captured_calls_carry_arguments_and_results() {
        let (_, profile) = captured(Program::exe(HEADLESS), Capture::new("kernel32!*", 2), &mut headless_host());
        let calls: Vec<(&str, &[u32], Returned, &str)> = profile
            .timeline
            .iter()
            .filter_map(|timed| if let Mark::Call { api, caller, args, returned } = &timed.mark { Some((api.as_str(), args.as_slice(), *returned, caller.as_str())) } else { None })
            .collect();
        assert!(!calls.is_empty());
        for (api, args, returned, caller) in &calls {
            assert!(api.starts_with("kernel32!"), "{api}");
            assert!(calls.iter().filter(|call| call.0 == *api).count() <= 2, "{api} は 2 回まで");
            assert!(caller.starts_with("program+0x"), "{api}: {caller}");
            if *api == "kernel32!GetStdHandle" {
                assert!(matches!(args, [0xFFFF_FFF4..=0xFFFF_FFF6]), "{args:x?}");
                assert!(matches!(returned, Returned::Value { .. }), "{returned:?}");
            }
        }
        assert!(calls.iter().any(|call| call.0 == "kernel32!GetStdHandle"), "{calls:?}");
        // 記録した API と同じ API の枠がある。
        let seen = names(&profile);
        for (api, ..) in &calls {
            assert!(seen.contains(&format!("[API] {api}")), "{api}");
        }
        // 型に合わなければ記録しない。
        let (_, none) = captured(Program::exe(HEADLESS), Capture::new("user32!*", 2), &mut headless_host());
        assert!(!none.timeline.iter().any(|timed| matches!(timed.mark, Mark::Call { .. })));
    }

    #[test]
    fn missing_imports_are_listed_before_the_first_one_is_called() {
        let program = Program::exe(DLL);
        let (outcome, profile) = captured(program, Capture::none(), &mut FakeHost::new(Behavior::default()));
        let End::Unsupported(Unsupported::Import { module, symbol }) = &outcome.end else { panic!("{:?}", outcome.end) };
        assert_eq!(module, "dllbase.dll");
        // 呼ばれた一つだけでなく、互換層に無い import の全てが並ぶ。呼ばれたのは止めたものだけ。
        assert!(profile.missing.len() > 1, "{:?}", profile.missing);
        let called: Vec<&Missing> = profile.missing.iter().filter(|missing| missing.called).collect();
        assert_eq!(called.len(), 1, "{called:?}");
        assert_eq!(called[0].module, "dllbase.dll");
        assert_eq!(called[0].symbol, symbol.clone());
        assert!(profile.missing.iter().all(|missing| std::path::Path::new(&missing.module)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))));
        assert_eq!(Profile::read(&profile.write()).unwrap(), profile);
    }

    /// 起動 (DLL を結ぶ) で止まっても、記録の終わり方はその理由 (「記録に無い」にしない)。
    #[test]
    fn a_start_failure_is_the_end_of_the_profile() {
        // dllbase.dll の名前で別の DLL を置くと、実行ファイルの import が結べずに起動で止まる。
        let libraries = [Library { name: "dllbase.dll", bytes: DLLMOD.into() }, Library { name: "dllmod.dll", bytes: DLLMOD.into() }];
        let (outcome, profile) = captured(Program::exe(DLL).with_libraries(&libraries), Capture::none(), &mut FakeHost::new(Behavior::default()));
        assert_eq!(outcome.steps, 0, "{:?}", outcome.end);
        let stops: Vec<&String> = profile.timeline.iter().filter_map(|timed| if let Mark::Stop { reason, .. } = &timed.mark { Some(reason) } else { None }).collect();
        assert_eq!(stops, vec![&format!("{:?}", outcome.end)]);
    }

    #[test]
    fn an_unsupported_stop_names_its_caller_stack() {
        let (_, profile) = captured(Program::exe(DLL), Capture::none(), &mut FakeHost::new(Behavior::default()));
        let stops: Vec<(&String, &Vec<String>)> = profile.timeline.iter().filter_map(|timed| if let Mark::Stop { reason, stack, .. } = &timed.mark { Some((reason, stack)) } else { None }).collect();
        assert_eq!(stops.len(), 1, "{stops:?}");
        let (reason, stack) = stops[0];
        assert!(reason.contains("dllbase.dll"), "{reason}");
        assert!(stack.iter().any(|frame| frame.contains("program+0x")), "{stack:?}");
        // 一番内側は止めた入口 (互換層に無い関数)。
        assert!(stack.last().is_some_and(|frame| frame.starts_with("[入口] ")), "{stack:?}");
        // 止まるまでに資源の量を少なくとも一度 (終わりに) 記録する。
        assert!(profile.timeline.iter().any(|timed| matches!(timed.mark, Mark::Gauges(_))));
    }

    #[test]
    fn a_profiled_run_records_gauges_and_sound_starvation() {
        let mut host = FakeHost::new(Behavior::default());
        let (outcome, profile) = captured(Program::exe(AUDIO), Capture::none(), &mut host);
        assert!(matches!(outcome.end, End::Exited { .. }), "{:?}", outcome.end);
        let count = |pick: fn(&Mark) -> bool| profile.timeline.iter().filter(|timed| pick(&timed.mark)).count();
        assert!(count(|mark| matches!(mark, Mark::SoundOpen { .. })) >= 1);
        assert!(count(|mark| matches!(mark, Mark::Sound { .. })) >= 1);
        let experience = Experience::of(&profile);
        assert!(experience.sound_starved >= 1, "{experience:?}");
        assert_eq!(experience.sound_starved, u64::try_from(count(|mark| matches!(mark, Mark::SoundStarved { .. }))).unwrap());
        assert!(experience.peak.get(Gauge::Threads) >= 1 && experience.peak.get(Gauge::GuestBytes) > 0, "{experience:?}");
        // 時系列の仮想の時刻は戻らない。
        assert!(profile.timeline.windows(2).all(|pair| pair[0].at_ns <= pair[1].at_ns));
        // 画面を出すゲストは、ホストへ出した画面を全て記録する。
        let mut shown = 0u64;
        for guest in [WINDOW, GDI, DDRAW] {
            let mut host = FakeHost::new(Behavior::default());
            let (_, profile) = captured(Program::exe(guest), Capture::none(), &mut host);
            let frames = u64::try_from(host.frames().len()).unwrap();
            assert_eq!(Experience::of(&profile).frames, frames);
            shown = shown.saturating_add(frames);
        }
        assert!(shown > 0);
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの標本の間隔でも、計測した実行は計測しない実行と同じ (予算を分けても止まり方と命令の数が同じ)。
        #[test]
        fn any_sampling_interval_gives_the_same_run(interval in 1u64..20_000, translated in any::<bool>()) {
            let sampling = NonZeroU64::new(interval);
            if translated {
                profiled(Program::exe(WINDOW), jit(), jit(), sampling);
            } else {
                profiled(Program::exe(WINDOW), Reference, Reference, sampling);
            }
        }
    }
}
