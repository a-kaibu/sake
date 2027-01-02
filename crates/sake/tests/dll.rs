//! 縦断シナリオ: 実行ファイルと同じ所の DLL (`guest/dll.c`・`guest/dllbase.c`・`guest/dllmod.c`)。
//! 依存の先からの初期化の関数の呼び出し、関数・データ・序数・転送の export、再配置、スレッドと
//! プロセスの初めと終わりの知らせの順が、偽のホストの様々な振る舞いの下で Windows 実機
//! (`guest/dll.golden`) と同じで、終わった後に資源が残らない。壊した DLL を置いても、ランタイムは
//! 内部の障害にならない。

#[cfg(test)]
#[path = "common/dlls.rs"]
mod dlls;

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod dll {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::end::{End, Unsupported};
    use sake_host_fake::{Behavior, FakeHost};
    use sake::pe::{Export, Feature, PeError, parse, parse_dll};
    use sake::run::{Library, Options, Outcome, Program};
    use sake_testkit::{DLL, DLLBASE, DLLMOD, DLL_EXIT, DLL_GOLDEN};
    use sake_windows::Run;

    fn execute(libraries: &[Library<'_>], behavior: Behavior) -> (Outcome, FakeHost) {
        let mut host = FakeHost::new(behavior);
        let outcome = host.run(Program::exe(DLL).with_libraries(libraries), Options::default());
        (outcome, host)
    }

    fn matches_windows(libraries: &[Library<'_>], behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(Program::exe(DLL).with_libraries(libraries), DLL_GOLDEN, DLL_EXIT, behavior)
    }


    /// `which` の側の DLL (真なら dllbase.dll) を `damaged` に替えて走らせた終わり方。
    fn end_with_damaged(damaged: &[u8], which: bool) -> End {
        let libraries = if which {
            [Library { name: "dllbase.dll", bytes: damaged.into() }, Library { name: "dllmod.dll", bytes: DLLMOD.into() }]
        } else {
            [Library { name: "dllbase.dll", bytes: DLLBASE.into() }, Library { name: "dllmod.dll", bytes: damaged.into() }]
        };
        let mut host = FakeHost::new(Behavior::default());
        host.run(Program::exe(DLL).with_libraries(&libraries), Options { step_limit: 2_000_000, ..Options::default() }).end
    }

    /// 乱数の試験で見つかった壊し方。dllmod.dll のループの命令が壊れて戻り番地の下の 1 バイトが書き換わり、
    /// 知らせの入口へ戻る (LLVM 23.1.7 で作った DLL)。
    #[test]
    fn a_return_into_the_attach_gate_keeps_the_runtime_whole() {
        let mut damaged = DLLMOD.to_vec();
        // 試験が出した入力は edits = [(Index(7373893789881292118), 52)]。Index は 64 ビットの固定小数点の割合で位置を選ぶ。
        let at = u128::from(7_373_893_789_881_292_118_u64).saturating_mul(u128::try_from(damaged.len()).unwrap()) >> 64;
        *damaged.get_mut(usize::try_from(at).unwrap()).unwrap() = 52;
        let end = end_with_damaged(&damaged, false);
        assert!(!matches!(end, End::Broken(_)), "{end:?}");
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(&super::dlls::both(), Behavior::default()), Ok(()));
    }

    /// ファイルの名前の大文字と小文字は区別しない。
    #[test]
    fn library_names_ignore_case() {
        let upper = [Library { name: "DLLBASE.DLL", bytes: DLLBASE.into() }, Library { name: "DllMod.Dll", bytes: DLLMOD.into() }];
        assert_eq!(matches_windows(&upper, Behavior::default()), Ok(()));
    }

    /// 同じ所に DLL が無ければ、OS の DLL として探し、互換層に無い関数の呼び出しで止まる。
    #[test]
    fn a_missing_library_is_looked_up_in_the_system() {
        let (outcome, _) = execute(&[], Behavior::default());
        assert!(matches!(&outcome.end, End::Unsupported(Unsupported::Import { module, .. }) if module == "dllbase.dll"), "{:?}", outcome.end);
    }

    /// 片方だけなら、もう片方の import は OS の DLL として探す。
    #[test]
    fn a_library_without_its_dependency_stops_at_the_dependency() {
        let (outcome, _) = execute(&[Library { name: "dllmod.dll", bytes: DLLMOD.into() }], Behavior::default());
        assert!(matches!(&outcome.end, End::Unsupported(Unsupported::Import { module, .. }) if module == "dllbase.dll"), "{:?}", outcome.end);
    }

    /// export の表: 名前・序数だけ・データ・転送。DLL と実行ファイルの取り違えは対応範囲の外。
    #[test]
    fn exports_are_read_by_name_ordinal_and_forward() {
        let image = parse_dll::<u32>(DLLMOD).unwrap();
        assert!(image.dll);
        assert!(matches!(image.exports.by_name("call_table"), Some(Export::Code(_))));
        assert!(matches!(image.exports.by_name("dll_value"), Some(Export::Code(_))));
        assert!(matches!(image.exports.by_ordinal(7), Some(Export::Code(_))));
        assert_eq!(image.exports.by_name("forwarded_thread_id"), Some(&Export::Forward("KERNEL32.GetCurrentThreadId".to_owned())));
        assert_eq!(image.exports.by_name("forwarded_count"), Some(&Export::Forward("dllbase.log_count".to_owned())));
        assert_eq!(image.exports.by_name("by_ordinal"), None);
        assert_eq!(image.exports.by_ordinal(6), None);
        assert_eq!(parse::<u32>(DLLMOD).err(), Some(PeError::Unsupported(Feature::Dll)));
        assert_eq!(parse_dll::<u32>(DLL).err(), Some(PeError::Unsupported(Feature::NotDll)));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、知らせの順と export の値は同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(&super::dlls::both(), behavior), Ok(()));
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 128, ..ProptestConfig::default() })]

        /// DLL のどのバイトを書き換えても、ランタイムは内部の障害にならない (壊れた DLL、無い export、
        /// 違う初期化など、どれかの終わり方になる)。
        #[test]
        fn any_damaged_library_keeps_the_runtime_whole(edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8), which in any::<bool>()) {
            let mut damaged = if which { DLLBASE.to_vec() } else { DLLMOD.to_vec() };
            for (at, value) in edits {
                let index = at.index(damaged.len());
                if let Some(byte) = damaged.get_mut(index) {
                    *byte = value;
                }
            }
            let end = end_with_damaged(&damaged, which);
            prop_assert!(!matches!(end, End::Broken(_)), "{:?}", end);
        }
    }
}
