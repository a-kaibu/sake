//! 縦断シナリオ: MCI の文字列の命令 (mciSendStringA) (`guest/mcistring.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/mcistring.golden`) と同じ。

#[cfg(test)]
mod mcistring {
    use sake::end::{End, Unsupported};
    use sake_winmm::cases::WinmmCase;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::Options;
    use sake_testkit::synth::{Arg, Call, Dll, program};
    use sake_windows::Run;

    /// `command` を一度送る実行の終わり。
    fn send(command: &str) -> End {
        let call = Call { dll: Dll::Winmm, function: "mciSendStringA", args: vec![Arg::Data(0), Arg::Value(0), Arg::Value(0), Arg::Value(0)] };
        let mut host = FakeHost::new(Behavior::default());
        host.run(&program(&[call], format!("{command}\0").as_bytes()), Options::default()).end
    }

    /// 開いていない別名は MCIERR_INVALID_DEVICE_NAME (263) を返す。開かずに使える装置の種類の名前は開いた装置へ届くので、
    /// 測っていない sake は同じ答えを返さずに対応範囲の外として止まる。全ての装置 (all) は、close だけを測ってあり 0 を返す。
    #[test]
    fn device_type_names_are_unsupported() {
        assert_eq!(send("close myalias"), End::Exited { code: 263, exception: None });
        assert_eq!(send("close all"), End::Exited { code: 0, exception: None });
        for command in ["stop all wait", "status all mode"] {
            assert_eq!(send(command), End::Unsupported(Unsupported::Api { api: "mciSendStringA", case: WinmmCase::DeviceTypeOrEmptyName.into() }), "{command}");
        }
        for name in ["cdaudio", "waveaudio", "sequencer", "avivideo", "mpegvideo", "videodisc", "vcr", "overlay", "scanner", "digitalvideo", "dat", "other", "mmmovie"] {
            for command in [format!("close {name}"), format!("stop {name} wait"), format!("status {name} mode")] {
                assert_eq!(send(&command), End::Unsupported(Unsupported::Api { api: "mciSendStringA", case: WinmmCase::DeviceTypeOrEmptyName.into() }), "{command}");
            }
        }
    }
}
