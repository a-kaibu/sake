//! 縦断シナリオ: MCI の文字列の命令 (mciSendStringA) (`guest/mcistring.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/mcistring.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod mcistring {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::end::{End, Unsupported};
    use sake::win::cases::{Case, WinmmCase};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::synth::{Arg, Call, Dll, program};
    use sake_testkit::{MCISTRING, MCISTRING_EXIT, MCISTRING_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(MCISTRING, MCISTRING_GOLDEN, MCISTRING_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// `command` を一度送る実行の終わり。
    fn send(command: &str) -> End {
        let call = Call { dll: Dll::Winmm, function: "mciSendStringA", args: vec![Arg::Data(0), Arg::Value(0), Arg::Value(0), Arg::Value(0)] };
        let mut host = FakeHost::new(Behavior::default());
        run(&mut host, &program(&[call], format!("{command}\0").as_bytes()), Options::default()).end
    }

    /// 開いていない別名は MCIERR_INVALID_DEVICE_NAME (263) を返す。開かずに使える装置の種類の名前 (と全ての
    /// 装置 all) は開いた装置へ届くので、測っていない sake は同じ答えを返さずに対応範囲の外として止まる。
    #[test]
    fn device_type_names_are_unsupported() {
        assert_eq!(send("close myalias"), End::Exited { code: 263, exception: None });
        for name in ["all", "cdaudio", "waveaudio", "sequencer", "avivideo", "mpegvideo", "videodisc", "vcr", "overlay", "scanner", "digitalvideo", "dat", "other", "mmmovie"] {
            for command in [format!("close {name}"), format!("stop {name} wait"), format!("status {name} mode")] {
                assert_eq!(send(&command), End::Unsupported(Unsupported::Api { api: "mciSendStringA", case: Case::Winmm(WinmmCase::DeviceTypeOrEmptyName) }), "{command}");
            }
        }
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
