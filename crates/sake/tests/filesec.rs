//! 縦断シナリオ: セキュリティ属性つきの CreateFileA (`guest/filesec.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/filesec.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod filesec {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::end::{End, Unsupported};
    use sake::win::cases::{Case, CoreCase};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::synth::{Arg, Call, Dll, Name, program};
    use sake_testkit::{FILESEC, FILESEC_EXIT, FILESEC_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(FILESEC, FILESEC_GOLDEN, FILESEC_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// セキュリティ記述子 (アクセスの制御) は sake が扱わないので、記述子を持つ属性の CreateFileA は開かずに
    /// 対応範囲の外として止まる (属性を読まずに開くと、記述子の指定まで黙って無視する)。
    #[test]
    fn a_security_descriptor_is_unsupported() {
        let attributes = [12u32, 0x100, 1].map(u32::to_le_bytes).concat();
        let open = Call {
            dll: Dll::Kernel32,
            function: "CreateFileA",
            args: vec![Arg::Name(Name::Data), Arg::Value(0x8000_0000), Arg::Value(3), Arg::Data(0), Arg::Value(3), Arg::Value(0x80), Arg::Value(0)],
        };
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, &program(&[open], &attributes), Options::default());
        assert_eq!(outcome.end, End::Unsupported(Unsupported::Api { api: "CreateFileA", case: Case::Core(CoreCase::SecurityDescriptorGiven) }));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}
