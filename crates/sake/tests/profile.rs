//! プロファイラーの計測点: 計測した実行は計測しない実行と同じ結果になり (終わり方・命令の数・
//! 仮想時刻・ホストから見えた全て)、記録はゲストの命令を全て一度ずつ数え、枠が入れ子として閉じ、
//! 段・Win32 API・kome の操作・ゲストの関数に名前を付ける。標本の間隔 (実行権の予算を分ける細かさ)
//! を変えても結果は変わらない (性質の試験)。

#[cfg(test)]
mod profile {
    use core::num::NonZeroU64;
    use std::collections::BTreeSet;

    use proptest::prelude::*;
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost, Seen};
    use sake::run::{Executor, Library, Metered, Options, Outcome, Program, Reference, run_program};
    use sake_meter::Meter;
    use sake_meter::profile::Profile;
    use sake_meter::recorder::{Clock, NoAllocs, Recorder};
    use sake_testkit::{DLL, DLLBASE, DLLMOD, DLL_EXIT, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, WINDOW, WINDOW_EXIT};
    use sake_wasm::TargetProfile;
    use sake_wasm::dispatch::{Limits, Translator};
    use sake_wasmi::{Instance, Wasmi};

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

    fn jit() -> Translator<Wasmi, Instance> {
        Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, Limits::DEFAULT)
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
        for name in ["[段] 参照実行器", "[段] 持ち上げ(SSA)", "[段] 簡約", "[段] 重複ロードの削減", "[段] 生成(最適化の段)", "[段] 読み込み(instantiate)", "[段] 初回呼び出し"] {
            assert!(seen.contains(name), "{name} が無い: {seen:?}");
        }
        // 翻訳の段は実行の中にある。
        for row in &profile.rows {
            if row.stack.last().is_some_and(|name| name == "[段] 持ち上げ(SSA)") {
                assert!(row.stack.iter().any(|name| name == "[段] 実行"), "{:?}", row.stack);
            }
        }
        let baseline = Translator::new(Wasmi::new().unwrap(), TargetProfile::BASELINE, Limits::DEFAULT);
        let again = Translator::new(Wasmi::new().unwrap(), TargetProfile::BASELINE, Limits::DEFAULT);
        let profile = profiled(Program::exe(HEADLESS), baseline, again, None);
        assert!(names(&profile).contains("[段] 翻訳(baseline)"));
        // 置き場が小さければ空にする段も現れる。
        let small = Limits { blocks: 2, bytes: 1 << 16 };
        let profile = profiled(Program::exe(HEADLESS), Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, small), Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, small), None);
        assert!(names(&profile).contains("[段] 置き場を空にする"));
    }

    #[test]
    fn dll_functions_are_named_by_their_exports() {
        let libraries = [Library { name: "dllbase.dll", bytes: DLLBASE }, Library { name: "dllmod.dll", bytes: DLLMOD }];
        let program = Program::exe(DLL).with_libraries(&libraries);
        let profile = profiled(program, Reference, Reference, NonZeroU64::new(1));
        assert_eq!(execute(program, &mut Reference).0.end, End::Exited { code: DLL_EXIT, exception: None });
        let seen = names(&profile);
        assert!(seen.iter().any(|name| name.starts_with("[ゲスト] dllbase.dll!") || name.starts_with("[ゲスト] dllmod.dll!")), "{seen:?}");
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

        /// どの標本の間隔でも、計測した実行は計測しない実行と同じ (予算を分けても止まり方と命令の数が同じ)。
        #[test]
        fn any_sampling_interval_gives_the_same_run(interval in 1u64..20_000, translated in any::<bool>()) {
            let sampling = NonZeroU64::new(interval);
            if translated {
                profiled(Program::exe(WINDOW), jit(), jit(), sampling);
            } else {
                profiled(Program::exe(WINDOW), Reference, Reference, sampling);
            }
            prop_assert_eq!(execute(Program::exe(WINDOW), &mut Reference).0.end, End::Exited { code: WINDOW_EXIT, exception: None });
            prop_assert_eq!(execute(Program::exe(HEADLESS), &mut Reference).0.end, End::Exited { code: HEADLESS_EXIT, exception: None });
        }
    }
}
